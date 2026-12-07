use super::*;
use crate::aggregate::aggregate;
use crate::config::{default_sections, Currency, Language, Theme};
use crate::export_calc::{context_stats, percentile};
use crate::record::Compaction;
use crate::export_md::{export_markdown, group};
use crate::monthly::compute_months;
use crate::locale::{Cur, Lang};
use crate::plan::detect_plan;
use crate::pricing::default_price_table;
use crate::project::default_project_roots;
use crate::snapshot::{build_snapshot, SnapshotInput};
use crate::stats::{compute_stats, with_titles};
use crate::test_support::record;
use crate::view_prefs::{ListSort, ModelSort, Periods, SessionSort, Tabs};
use chrono::{Duration, TimeZone};
use serde_json::{json, Value};

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, 27, 3, 0, 0).unwrap()
}

fn jst() -> FixedOffset {
    FixedOffset::east_opt(9 * 3600).unwrap()
}

fn rec(id: &str, model: &str, ts: DateTime<Utc>, session: &str, cwd: &str, side: bool) -> UsageRecord {
    UsageRecord { session_id: Some(session.into()), cwd: Some(cwd.into()), is_sidechain: side, ..record(id, model, ts) }
}

/// 2026-09-27 12:00 JST を基準にした見本。値は手計算できる大きさにしてある
/// （Opus 5.5: 入力4、出力20、5分書き込み5、1時間書き込み8、読み出し0.2。Sonnet 5.5: 入力2、出力10、読み出し0.2。100万トークンあたり）
fn records() -> Vec<UsageRecord> {
    let alpha = "/home/u/projects/alpha";
    vec![
        // 20日前（7日の外、30日の内）。$0.4 + $0.02 = $0.42、入力側 100,000
        UsageRecord { input: 100_000, output: 1_000, ..rec("a", "claude-opus-5-5", now() - Duration::days(20), "s1", alpha, false) },
        // 今日。入力 $0.04 + 1時間書き込み $0.32 + 読み出し $0.02 + 出力 $0.04 = $0.42、入力側 150,000
        UsageRecord { input: 10_000, cache_write_1h: 40_000, cache_read: 100_000, output: 2_000, ..rec("b", "claude-opus-5-5", now(), "s1", alpha, false) },
        // 今日のサブエージェント。$0.04 + $0.05 = $0.09、入力側 20,000
        UsageRecord { input: 20_000, output: 5_000, ..rec("c", "claude-sonnet-5-5", now(), "s1", alpha, true) },
        // 別の会話。ホームの直下の work。出力 1万 = $0.10、入力側 0
        UsageRecord { output: 10_000, ..rec("d", "claude-sonnet-5-5", now(), "s2", "/home/alice/work", false) },
        // 43日前（2026-08-15）の会話のない応答。ログの開始日を8月にする
        UsageRecord { output: 100, session_id: None, ..record("f", "claude-sonnet-5-5", now() - Duration::days(43)) },
    ]
}

fn snapshot(recs: &[&UsageRecord], lang: Lang, cur: Cur) -> Snapshot {
    let prices = default_price_table();
    let titles = std::collections::HashMap::from([("s1".to_string(), "設定画面を直す | 表".to_string())]);
    let stats = with_titles(compute_stats(recs, now(), jst(), &prices, &default_project_roots()), &titles);
    build_snapshot(SnapshotInput {
        plan: Some(detect_plan("pro", Some("default_claude_ai"))),
        plan_monthly_usd: Some(20.0),
        usd_jpy: 150.0,
        prices: &prices,
        tz: jst(),
        stats: &stats,
        months: &stats.months,
        days: &stats.days,
        language: lang,
        currency: cur,
        language_setting: Language::Auto,
        currency_setting: Currency::Auto,
        panel_width: 440.0,
        opacity: 1.0,
        custom_accent: None,
        custom_sub: None,
        custom_background: None,
        log_interval_secs: 60,
        quota_interval_secs: 300,
        sections: default_sections(),
        tabs: Tabs::default(),
        periods: Periods::default(),
        model_sort: ModelSort::default(),
        session_sort: SessionSort::Recent,
        project_sort: ListSort::Cost,
        list_limit: 5,
        pinned: false,
        always_on_top: true,
        theme: Theme::Terracotta,
        accent_color: None,
        quota_windows: &[],
        quota_fetched_at: None,
        quota_issue: None,
        quota_source: crate::quota::QuotaSource::None,
        use_login_token: true,
        token_notice_shown: true,
        show_quota: true,
        aggregate: aggregate(recs.iter().copied(), now(), jst(), &prices),
        scanned_at: Some(now()),
        notes: Vec::new(),
        sources: Vec::new(),
        now: now(),
    })
}

const PLAN_FEE: f64 = 20.0;

fn export_fee(recs: &[UsageRecord], prices: &PriceTable, lang: Lang, fee: Option<f64>) -> ExportDoc {
    export_full(recs, &[], prices, lang, fee)
}

fn export_full(recs: &[UsageRecord], compactions: &[Compaction], prices: &PriceTable, lang: Lang, fee: Option<f64>) -> ExportDoc {
    let refs: Vec<&UsageRecord> = recs.iter().collect();
    let snap = snapshot(&refs, lang, Cur::Usd);
    let titles = std::collections::HashMap::from([("s1".to_string(), "設定画面を直す | 表".to_string())]);
    let months = compute_months(refs.iter().copied(), jst());
    build_export(&ExportInput { snap: &snap, records: &refs, compactions, titles: &titles, prices, roots: &default_project_roots(), months: &months, plan_monthly_usd: fee, tz: jst() })
}

fn export_with(recs: &[UsageRecord], prices: &PriceTable, lang: Lang) -> ExportDoc {
    export_fee(recs, prices, lang, Some(PLAN_FEE))
}

fn export(lang: Lang) -> ExportDoc {
    export_with(&records(), &default_price_table(), lang)
}

fn json_of(doc: &ExportDoc) -> Value {
    serde_json::from_str(&to_json(doc).unwrap()).unwrap()
}

fn keys(v: &Value) -> Vec<&str> {
    v.as_object().unwrap().keys().map(String::as_str).collect()
}

fn has_keys(v: &Value, expected: &[&str]) {
    let got = keys(v);
    for k in expected {
        assert!(got.contains(k), "{k} が無い: {got:?}");
    }
}

/// オブジェクトのうち、指定のキーを持つものの数
fn count_objects_with_key(v: &Value, key: &str) -> usize {
    match v {
        Value::Object(m) => usize::from(m.contains_key(key)) + m.values().map(|c| count_objects_with_key(c, key)).sum::<usize>(),
        Value::Array(a) => a.iter().map(|c| count_objects_with_key(c, key)).sum(),
        _ => 0,
    }
}

#[test]
fn json_has_v3_keys_in_reading_order() {
    let text = to_json(&export(Lang::Ja)).unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["schemaVersion"], 3);
    assert_eq!(v["app"], "c-usage-widget");
    assert_eq!(v["utcOffset"], "+09:00");
    // 前提 → 答え → 根拠 → 推移の順（serde_json の map は挿入順を保たないので、本文の出現位置で見る）
    let order = [
        "\"schemaVersion\":", "\"utcOffset\":", "\"howToUse\":", "\"notes\":{", "\"scope\":{", "\"plan\":{", "\"pricing\":{", "\"signals\":{", "\"window\":{", "\"cacheWrites\":{", "\"bySubagentType\":[", "\"startContext\":{", "\"byModelRole\":[", "\"context\":{\"buckets\"", "\"sessions\":{", "\"projects\":{", "\"otherWindows\":[", "\"months\":[",
    ];
    let pos: Vec<usize> = order.iter().map(|k| text.find(k).unwrap_or_else(|| panic!("{k} が無い"))).collect();
    assert!(pos.windows(2).all(|w| w[0] < w[1]), "{pos:?}");
    has_keys(&v, &["generatedAt"]);
    has_keys(&v["notes"], &["apiCall", "contextTokens", "costUsd", "signals", "cacheWrites", "startContext", "bySubagentType", "compactions", "window", "project", "saved", "status"]);
    assert!(v["notes"]["status"].as_str().unwrap().contains("schemaVersion") && v["notes"]["status"].as_str().unwrap().contains("β版"));
    assert!(v["howToUse"].as_str().unwrap().contains("Claude Code の設定"));
    assert!(v["notes"]["cacheWrites"].as_str().unwrap().contains("20,000") && v["notes"]["cacheWrites"].as_str().unwrap().contains("優先順位"));
    has_keys(&v["cacheWrites"], &["idleOverTtl", "streamStart", "modelSwitch", "afterCompact", "incrementalUsd"]);
    has_keys(&v["cacheWrites"]["idleOverTtl"], &["main", "subagent"]);
    has_keys(&v["cacheWrites"]["idleOverTtl"]["main"], &["n", "tokens", "costUsd"]);
    has_keys(&v["startContext"], &["main", "subagent"]);
    has_keys(&v["startContext"]["main"], &["p50", "p90", "cacheReadShare"]);
    // 圧縮が 1 件もなければ context.compactions は出ない
    assert!(v["context"].get("compactions").is_none());
    has_keys(&v["scope"], &["logStart", "logEnd", "apiCalls", "excluded", "notModeled"]);
    has_keys(&v["pricing"], &["asOf", "usdPerMTok", "userOverridden", "unpricedModels"]);
    has_keys(&v["signals"], &["costUsd", "hasUnpriced", "costByKindUsd", "subagentCostShare", "cacheHitRate", "cacheWriteCostShare", "contextP90", "over150kResponseShare"]);
    has_keys(&v["signals"]["costByKindUsd"], &["input", "output", "cacheWrite5m", "cacheWrite1h", "cacheRead"]);
    has_keys(&v["window"], &["key", "from", "to", "effectiveFrom", "truncated"]);
    has_keys(&v["byModelRole"][0], &["model", "role", "apiCalls", "tokens", "costUsd", "context"]);
    has_keys(&v["byModelRole"][0]["context"], &["p50", "p90", "max"]);
    has_keys(&v["context"]["buckets"], &["lt50k", "50to150k", "150to400k", "gte400k"]);
    has_keys(&v["sessions"], &["count", "top"]);
    has_keys(&v["sessions"]["top"][0], &["id", "title", "project", "lastAt", "mainModel", "apiCalls", "costUsd", "subagentCostShare", "contextMax", "outputTokens", "compactions", "idleRewriteUsd"]);
    has_keys(&v["projects"], &["count", "top"]);
    has_keys(&v["projects"]["top"][0], &["name", "sessions", "apiCalls", "costUsd"]);
    has_keys(&v["months"][0], &["month", "coverageFrom", "inProgress", "costUsd"]);
    assert!(v["notes"]["costUsd"].as_str().unwrap().contains("hasUnpriced"));
    // 圧縮形式（改行も字下げもない）
    assert!(!text.contains('\n') && !text.contains("  "));
}

#[test]
fn v2_keys_are_gone() {
    let text = to_json(&export(Lang::Ja)).unwrap();
    for old in [
        "periods", "heatmap30d", "savingsHistory", "modelMix", "\"whole\"", "monthlyCost", "definitions", "assumptions", "savedVsUncachedUsd", "longContextShare", "\"language\"", "\"currency\"", "sourceFiles",
        "usdJpy", "startedAt", "\"label\"", "totalTokens", "costShare", "outputPerCall", "\"jpy\"", "modelRoles", "\"lead\"",
    ] {
        assert!(!text.contains(old), "{old}");
    }
}

#[test]
fn model_role_rows_appear_only_in_by_model_role() {
    let mut recs = records();
    for i in 0..5u64 {
        recs.push(UsageRecord { output: 50, ..rec(&format!("m{i}"), "claude-sonnet-5-5", now(), &format!("m{i}"), "/home/u/projects/zeta", i % 2 == 0) });
    }
    let v = json_of(&export_with(&recs, &default_price_table(), Lang::En));
    let rows = v["byModelRole"].as_array().unwrap().len();
    assert!(rows >= 3);
    assert_eq!(count_objects_with_key(&v, "role"), rows);
}

#[test]
fn only_one_window_has_detail_and_others_are_totals() {
    let v = json_of(&export(Lang::Ja));
    assert!(v.get("periods").is_none());
    assert_eq!(v["window"]["key"], "30d");
    let others = v["otherWindows"].as_array().unwrap();
    assert_eq!(others.iter().map(|o| o["key"].as_str().unwrap()).collect::<Vec<_>>(), ["7d", "90d"]);
    // 7日は b、c、d: $0.42 + $0.09 + $0.10
    let w7 = &others[0];
    assert_eq!(w7["costUsd"], 0.61);
    assert_eq!(w7["apiCalls"], 3);
    // 0.09 ÷ 0.61、100,000 ÷ (150,000 + 20,000 + 0)、入力側 [0, 20,000, 150,000] の p90
    assert_eq!((w7["subagentCostShare"].as_f64(), w7["cacheHitRate"].as_f64(), w7["contextP90"].as_u64()), (Some(0.148), Some(0.588), Some(150_000)));
    assert_eq!(w7["effectiveFrom"], "2026-09-21");
    // 90日は a、b、c、d（f は43日前で、90日には入る）: 0.42 + 0.42 + 0.09 + 0.10 + 0.001
    assert_eq!(others[1]["apiCalls"], 5);
    assert_eq!(others[1]["costUsd"], 1.03);
    assert_eq!(others[1]["effectiveFrom"], "2026-08-15");
    // 合計だけ。詳細の項目は持たない
    for o in others {
        assert!(o.get("byModelRole").is_none() && o.get("sessions").is_none() && o.get("truncated").is_none());
    }
}

#[test]
fn scope_and_window_dates() {
    let v = json_of(&export(Lang::Ja));
    let c = &v["scope"];
    assert_eq!((c["logStart"].as_str(), c["logEnd"].as_str(), c["apiCalls"].as_u64()), (Some("2026-08-15"), Some("2026-09-27"), Some(5)));
    assert!(!c["excluded"].as_array().unwrap().is_empty() && !c["notModeled"].as_array().unwrap().is_empty());
    let w = &v["window"];
    assert_eq!((w["from"].as_str(), w["to"].as_str(), w["effectiveFrom"].as_str(), w["truncated"].as_bool()), (Some("2026-08-29"), Some("2026-09-27"), Some("2026-08-29"), Some(false)));
    // ログが期間より短ければ（最初の応答は 9/7）、実効の開始日はログの開始日で truncated が真
    let mut recs = records();
    recs.retain(|r| r.id != "f");
    let v = json_of(&export_with(&recs, &default_price_table(), Lang::Ja));
    let w = &v["window"];
    assert_eq!((w["from"].as_str(), w["effectiveFrom"].as_str(), w["truncated"].as_bool()), (Some("2026-08-29"), Some("2026-09-07"), Some(true)));
    assert_eq!(v["otherWindows"][1]["effectiveFrom"], "2026-09-07");
    assert_eq!(v["otherWindows"][0]["effectiveFrom"], "2026-09-21");
}

#[test]
fn signals_hold_the_window_values() {
    let v = json_of(&export(Lang::Ja));
    let s = &v["signals"];
    // 30日は a、b、c、d: 入力 0.40+0.04+0.04、出力 0.02+0.04+0.05+0.10、1時間書き込み 0.32、読み出し 0.02
    assert_eq!(s["costByKindUsd"], json!({"input": 0.48, "output": 0.21, "cacheWrite5m": 0.0, "cacheWrite1h": 0.32, "cacheRead": 0.02}));
    assert_eq!(s["costUsd"], 1.03);
    assert_eq!(s["hasUnpriced"], false);
    // 0.09 ÷ 1.03
    assert_eq!(s["subagentCostShare"], 0.087);
    // 100,000 ÷ (100,000 + 150,000 + 20,000 + 0)
    assert_eq!(s["cacheHitRate"], 0.37);
    // 0.32 ÷ 1.03
    assert_eq!(s["cacheWriteCostShare"], 0.311);
    // 入力側は [0, 20,000, 100,000, 150,000]。nearest-rank の p90 は4番目
    assert_eq!(s["contextP90"], 150_000);
    // 15万ちょうどは「超えた」に入らない
    assert_eq!(s["over150kResponseShare"], 0.0);
}

#[test]
fn over_150k_share_counts_responses_not_tokens() {
    let mut recs = records();
    // 150,001 は超える。小さな応答 1 件と大きな応答 1 件を足し、トークン比と応答数の比を区別する
    recs.push(UsageRecord { input: 150_001, ..rec("big", "claude-opus-5-5", now(), "s1", "/home/u/projects/alpha", false) });
    let v = json_of(&export_with(&recs, &default_price_table(), Lang::Ja));
    // 5件のうち 30日に入る 5 件（a b c d big）で超えるのは 1 件
    assert_eq!(v["signals"]["over150kResponseShare"], 0.2);
}

#[test]
fn by_model_role_rows_and_context() {
    let v = json_of(&export(Lang::Ja));
    let rows = v["byModelRole"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    // 金額の多い順: Opus メイン 0.84、Sonnet メイン 0.10、Sonnet サブ 0.09
    let r0 = &rows[0];
    assert_eq!((r0["model"].as_str(), r0["role"].as_str(), r0["apiCalls"].as_u64()), (Some("claude-opus-5-5"), Some("main"), Some(2)));
    assert_eq!(r0["costUsd"], json!({"input": 0.44, "output": 0.06, "cacheWrite5m": 0.0, "cacheWrite1h": 0.32, "cacheRead": 0.02}));
    assert_eq!(r0["tokens"]["cacheRead"], 100_000);
    // Opus メインの入力側は [100,000, 150,000]
    assert_eq!(r0["context"], json!({"p50": 100_000, "p90": 150_000, "max": 150_000}));
    assert_eq!((rows[1]["model"].as_str(), rows[1]["role"].as_str(), rows[1]["costUsd"]["output"].as_f64()), (Some("claude-sonnet-5-5"), Some("main"), Some(0.10)));
    assert_eq!((rows[2]["role"].as_str(), rows[2]["costUsd"]["input"].as_f64(), rows[2]["costUsd"]["output"].as_f64()), (Some("subagent"), Some(0.04), Some(0.05)));
    // 応答数の割合。[0, 20,000, 100,000, 150,000]
    assert_eq!(v["context"]["buckets"], json!({"lt50k": 0.5, "50to150k": 0.25, "150to400k": 0.25, "gte400k": 0.0}));
}

#[test]
fn signals_are_aggregated_separately_from_rows() {
    let v = json_of(&export(Lang::Ja));
    let rows = v["byModelRole"].as_array().unwrap();
    for kind in ["input", "output", "cacheWrite5m", "cacheWrite1h", "cacheRead"] {
        let sum: f64 = rows.iter().map(|r| r["costUsd"][kind].as_f64().unwrap()).sum();
        let total = v["signals"]["costByKindUsd"][kind].as_f64().unwrap();
        assert!((sum - total).abs() < 0.006, "{kind}: 行の合計 {sum} と signals {total}");
    }
    let all: f64 = ["input", "output", "cacheWrite5m", "cacheWrite1h", "cacheRead"].iter().map(|k| v["signals"]["costByKindUsd"][k].as_f64().unwrap()).sum();
    assert!((all - v["signals"]["costUsd"].as_f64().unwrap()).abs() < 0.006);
}

#[test]
fn sessions_top_has_window_values_without_model_rows() {
    let v = json_of(&export(Lang::Ja));
    let s = &v["sessions"];
    assert_eq!(s["count"], 2);
    let top = s["top"].as_array().unwrap();
    // 金額の多い順: s1 は a、b、c で $0.93、s2 は $0.10
    let s1 = &top[0];
    assert_eq!((s1["id"].as_str(), s1["title"].as_str(), s1["project"].as_str(), s1["mainModel"].as_str()), (Some("s1"), Some("設定画面を直す | 表"), Some("alpha"), Some("claude-opus-5-5")));
    assert_eq!((s1["apiCalls"].as_u64(), s1["costUsd"].as_f64(), s1["contextMax"].as_u64()), (Some(3), Some(0.93), Some(150_000)));
    // 0.09 ÷ 0.93
    assert_eq!(s1["subagentCostShare"], 0.097);
    assert_eq!(s1["lastAt"], "2026-09-27T03:00:00Z");
    assert_eq!((top[1]["id"].as_str(), top[1]["costUsd"].as_f64(), top[1]["project"].as_str()), (Some("s2"), Some(0.10), Some("~/work")));
    // 会話ごとのモデル行も、全期間の値も持たない
    for k in ["modelRoles", "whole", "inWindow", "startedAt", "lead"] {
        assert!(s1.get(k).is_none(), "{k}");
    }
}

#[test]
fn main_model_is_null_without_main_responses() {
    let mut recs = records();
    recs.push(UsageRecord { output: 1_000, ..rec("only-sub", "claude-sonnet-5-5", now(), "s9", "/home/u/projects/gamma", true) });
    let v = json_of(&export_with(&recs, &default_price_table(), Lang::Ja));
    let s9 = v["sessions"]["top"].as_array().unwrap().iter().find(|s| s["id"] == "s9").unwrap().clone();
    assert!(s9["mainModel"].is_null());
    assert_eq!(s9["subagentCostShare"], 1.0);
}

#[test]
fn percentiles_use_nearest_rank() {
    let ten: Vec<u64> = (1..=10).collect();
    assert_eq!(percentile(&ten, 0.5), 5);
    assert_eq!(percentile(&ten, 0.9), 9);
    assert_eq!(percentile(&ten, 1.0), 10);
    assert_eq!(percentile(&[7], 0.9), 7);
    assert_eq!(percentile(&[], 0.5), 0);
    assert_eq!(context_stats(&[400, 100, 300, 200]), ContextStats { avg: 250, p50: 200, p90: 400, max: 400 });
    assert_eq!(context_stats(&[]), ContextStats::default());
}

#[test]
fn lists_are_top_n_by_cost_with_total_count() {
    let mut recs = records();
    // 30 件の安い会話を足す。金額は i ごとに増える
    for i in 0..30u64 {
        recs.push(UsageRecord { output: 100 + i, ..rec(&format!("x{i}"), "claude-sonnet-5-5", now(), &format!("x{i:02}"), &format!("/srv/p{i}/w"), false) });
    }
    let v = json_of(&export_with(&recs, &default_price_table(), Lang::Ja));
    let s = &v["sessions"];
    assert_eq!(s["count"], 32);
    let items = s["top"].as_array().unwrap();
    assert_eq!(items.len(), SESSION_ITEMS);
    assert_eq!(items[0]["id"], "s1");
    assert_eq!(items[1]["id"], "s2");
    // 金額の降順。残りは安い会話のうち出力の多い順
    let costs: Vec<f64> = items.iter().map(|x| x["costUsd"].as_f64().unwrap()).collect();
    assert!(costs.windows(2).all(|w| w[0] >= w[1]), "{costs:?}");
    assert_eq!(items[2]["id"], "x29");
    let pr = &v["projects"];
    assert_eq!(pr["count"], 32);
    assert_eq!(pr["top"].as_array().unwrap().len(), PROJECT_ITEMS);
}

#[test]
fn equal_cost_sessions_are_ordered_by_recency() {
    let recs = vec![
        UsageRecord { output: 10_000, ..rec("old", "claude-sonnet-5-5", now() - Duration::days(3), "sold", "/home/u/projects/p1", false) },
        UsageRecord { output: 10_000, ..rec("new", "claude-sonnet-5-5", now() - Duration::days(1), "snew", "/home/u/projects/p2", false) },
    ];
    let v = json_of(&export_with(&recs, &default_price_table(), Lang::Ja));
    let ids: Vec<&str> = v["sessions"]["top"].as_array().unwrap().iter().map(|s| s["id"].as_str().unwrap()).collect();
    assert_eq!(ids, ["snew", "sold"]);
    let names: Vec<&str> = v["projects"]["top"].as_array().unwrap().iter().map(|s| s["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["p2", "p1"]);
}

#[test]
fn home_directory_never_reaches_the_export() {
    let doc = export(Lang::Ja);
    let v = json_of(&doc);
    let names: Vec<&str> = v["projects"]["top"].as_array().unwrap().iter().map(|p| p["name"].as_str().unwrap()).collect();
    // s1 の alpha は $0.93、s2 の /home/alice/work は ~/work
    assert_eq!(names, ["alpha", "~/work"]);
    assert!(!to_json(&doc).unwrap().contains("alice"));
    assert!(!export_markdown(&doc, Lang::Ja).contains("alice"));
}

#[test]
fn project_of_a_session_is_one_name_and_counts_agree() {
    let alpha = "/home/u/projects/alpha";
    let recs = vec![
        UsageRecord { output: 10_000, ..rec("p1", "claude-sonnet-5-5", now(), "s1", alpha, false) },
        UsageRecord { output: 10_000, ..rec("p2", "claude-sonnet-5-5", now(), "s1", alpha, false) },
        // 作業中に別のプロジェクトへ cd した 1 件。会話の名前は多数派の alpha のまま
        UsageRecord { output: 10_000, ..rec("p3", "claude-sonnet-5-5", now(), "s1", "/home/u/projects/beta", false) },
    ];
    let v = json_of(&export_with(&recs, &default_price_table(), Lang::Ja));
    assert_eq!(v["sessions"]["top"][0]["project"], "alpha");
    let projects = v["projects"]["top"].as_array().unwrap();
    assert_eq!(projects.len(), 1, "{projects:?}");
    assert_eq!(projects[0], json!({"name": "alpha", "sessions": 1, "apiCalls": 3, "costUsd": 0.3}));
}

#[test]
fn months_carry_usd_only_and_no_saved() {
    let v = json_of(&export(Lang::Ja));
    assert_eq!(v["plan"], json!({"name": "Claude Pro", "monthlyUsd": 20.0}));
    let months = v["months"].as_array().unwrap();
    let by = |m: &str| months.iter().find(|x| x["month"] == m).unwrap();
    // 9月の最初の応答は 9/7 だが、ログは 8/15 から読めているので 9/1 から記録がある
    assert_eq!((by("2026-09")["coverageFrom"].as_str(), by("2026-09")["inProgress"].as_bool()), (Some("2026-09-01"), Some(true)));
    assert_eq!((by("2026-08")["coverageFrom"].as_str(), by("2026-08")["inProgress"].as_bool()), (Some("2026-08-15"), Some(false)));
    // 9月: 0.42 + 0.42 + 0.09 + 0.10 = 1.03。円も節約額も持たない
    assert_eq!(by("2026-09")["costUsd"], 1.03);
    for m in months {
        assert!(m.get("saved").is_none() && m.get("cost").is_none() && m.get("jpy").is_none(), "{m}");
    }
    // 月額が分からないとき
    let v = json_of(&export_fee(&records(), &default_price_table(), Lang::Ja, None));
    assert_eq!(v["plan"], json!({"name": "Claude Pro", "monthlyUsd": null}));
}

#[test]
fn markdown_computes_saved_from_cost_and_plan_fee() {
    // 月額 20 ドルに届かない月は 0
    let md = export_markdown(&export(Lang::Ja), Lang::Ja);
    assert!(md.contains("| 2026-09 (集計中) | 2026-09-01 | $1.03 | $0.00 |"), "{md}");
    // 月額 0.5 ドルなら 1.03 - 0.5 = 0.53。8月の 0.001 ドルは 0
    let doc = export_fee(&records(), &default_price_table(), Lang::Ja, Some(0.5));
    let md = export_markdown(&doc, Lang::Ja);
    assert!(md.contains("| 2026-09 (集計中) | 2026-09-01 | $1.03 | $0.53 |"), "{md}");
    assert!(md.contains("| 2026-08 | 2026-08-15 | $0.00 | $0.00 |"), "{md}");
    // 月額が分からなければ節約額は出さない
    let md = export_markdown(&export_fee(&records(), &default_price_table(), Lang::Ja, None), Lang::Ja);
    assert!(md.contains("| 2026-09 (集計中) | 2026-09-01 | $1.03 | - |"), "{md}");
}

#[test]
fn pricing_lists_models_in_use_and_marks_overrides() {
    let v = json_of(&export(Lang::Ja));
    let pr = &v["pricing"];
    assert_eq!(pr["asOf"], "2026-12-06");
    assert_eq!(pr["usdPerMTok"]["claude-opus-5-5"], json!({"input": 4.0, "output": 20.0, "cacheWrite5m": 5.0, "cacheWrite1h": 8.0, "cacheRead": 0.2}));
    assert_eq!(keys(&pr["usdPerMTok"]), ["claude-opus-5-5", "claude-sonnet-5-5"]);
    assert_eq!(pr["userOverridden"], json!([]));
    assert_eq!(pr["unpricedModels"], json!([]));
    assert!(pr.get("notModeled").is_none());

    let mut prices = default_price_table();
    prices.get_mut("claude-sonnet-5-5").unwrap().input = 3.0;
    let mut recs = records();
    recs.push(UsageRecord { output: 1, ..rec("u", "claude-next-1", now(), "s3", "/srv/q/r", false) });
    let v = json_of(&export_with(&recs, &prices, Lang::Ja));
    assert_eq!(v["pricing"]["userOverridden"], json!(["claude-sonnet-5-5"]));
    assert_eq!(v["pricing"]["unpricedModels"], json!(["claude-next-1"]));
    assert_eq!(v["pricing"]["usdPerMTok"]["claude-sonnet-5-5"]["input"], 3.0);
    // 単価のないモデルは金額に入らず、行は unpriced で金額は 0
    assert_eq!(v["signals"]["hasUnpriced"], true);
    let row = v["byModelRole"].as_array().unwrap().iter().find(|r| r["model"] == "claude-next-1").unwrap().clone();
    assert_eq!(row["unpriced"], true);
    assert_eq!(row["costUsd"], json!({"input": 0.0, "output": 0.0, "cacheWrite5m": 0.0, "cacheWrite1h": 0.0, "cacheRead": 0.0}));
    // 単価のある行には unpriced を書かない
    assert!(v["byModelRole"][0].get("unpriced").is_none());
    // 単価のないモデルの応答は、金額に出ないだけで応答数には入る
    assert_eq!(v["scope"]["apiCalls"], 6);
    // 単価を変えた Sonnet の金額: 入力 20,000 トークン × $3 = 0.06（サブ）
    let sub = v["byModelRole"].as_array().unwrap().iter().find(|r| r["model"] == "claude-sonnet-5-5" && r["role"] == "subagent").unwrap().clone();
    assert_eq!(sub["costUsd"]["input"], 0.06);
}

#[test]
fn shares_have_three_decimals_and_money_two() {
    let v = json_of(&export(Lang::Ja));
    let decimals = |x: f64, n: i32| ((x * 10f64.powi(n)).round() - x * 10f64.powi(n)).abs() < 1e-6;
    let s = &v["signals"];
    for path in [&s["cacheHitRate"], &s["cacheWriteCostShare"], &s["subagentCostShare"], &s["over150kResponseShare"], &v["sessions"]["top"][0]["subagentCostShare"]] {
        assert!(decimals(path.as_f64().unwrap(), 3), "{path}");
    }
    for path in [&s["costUsd"], &s["costByKindUsd"]["cacheWrite1h"], &v["months"][0]["costUsd"], &v["sessions"]["top"][0]["costUsd"], &v["byModelRole"][0]["costUsd"]["input"]] {
        assert!(decimals(path.as_f64().unwrap(), 2), "{path}");
    }
}

#[test]
fn size_stays_flat_with_many_sessions_and_models() {
    let models = ["claude-opus-5-5", "claude-sonnet-5-5", "claude-opus-4-8", "claude-sonnet-4-8", "claude-haiku-4-8", "claude-haiku-5-0"];
    let prices = default_price_table();
    let mut recs = Vec::new();
    for i in 0..200u64 {
        let model = models[(i % 6) as usize];
        recs.push(UsageRecord {
            input: 1_000 + i,
            output: 500 + i,
            ..rec(&format!("r{i}"), model, now() - Duration::hours(i as i64 % 40), &format!("sess{i:03}"), &format!("/home/u/projects/proj{i:03}"), i % 2 == 0)
        });
        // サブエージェントの種類が 12 あり、行が増える方向に振る
        if let Some(last) = recs.last_mut().filter(|r| r.is_sidechain) {
            last.agent_type = Some(format!("type{}", i % 12));
            last.agent_id = Some(format!("ag{i}"));
        }
        // メインとサブの両方をそろえ、行が増える方向に振る
        recs.push(UsageRecord { output: 300 + i, ..rec(&format!("q{i}"), model, now() - Duration::hours(i as i64 % 40), &format!("sess{i:03}"), &format!("/home/u/projects/proj{i:03}"), i % 2 == 1) });
    }
    // 圧縮も会話の数だけある
    let comps: Vec<Compaction> = (0..200)
        .map(|i| Compaction { uuid: format!("c{i}"), session_id: format!("sess{i:03}"), timestamp: now() - Duration::hours(i % 40), is_sidechain: false, trigger: "auto".into(), pre_tokens: 300_000, post_tokens: None })
        .collect();
    let doc = export_full(&recs, &comps, &prices, Lang::En, Some(PLAN_FEE));
    let v = json_of(&doc);
    assert_eq!(v["sessions"]["count"], 200);
    assert_eq!(v["projects"]["count"], 200);
    assert!(v["byModelRole"].as_array().unwrap().len() >= 10);
    let size = to_json(&doc).unwrap().len();
    assert!(size < 18_000, "{size} バイト");
    // 上位の件数が効いている（外すと 200 件に比例して増える）
    assert_eq!(v["sessions"]["top"].as_array().unwrap().len(), SESSION_ITEMS);
    assert_eq!(v["projects"]["top"].as_array().unwrap().len(), PROJECT_ITEMS);
    // サブエージェントの種類の行にも上限がある（12 種が other を含めて 8 行）
    assert_eq!(v["bySubagentType"].as_array().unwrap().len(), crate::export_evidence::SUBAGENT_ROWS);
    assert_eq!(v["bySubagentType"][7]["agentType"], "other");
    assert_eq!(v["context"]["compactions"]["count"], 200);
}

#[test]
fn markdown_is_a_one_page_summary_of_the_json() {
    let doc = export(Lang::Ja);
    let v = json_of(&doc);
    let md = export_markdown(&doc, Lang::Ja);
    assert!(md.contains("数字の正は同名の JSON"), "{md}");
    assert!(md.starts_with("# Claude Code の使用量\n\n> このファイルを読み、Claude Code の設定"), "{md}");
    // キャッシュ書き込みの原因: b の 40k は前の入力側 100k の半分に届かず、通常の増加
    assert!(md.contains("- 通常の増加: $0.32"), "{md}");
    assert!(md.contains("| 流れの最初 | $0.00 (0) | $0.00 (0) |"), "{md}");
    // 期間の見出しは 1 つ。ほかの期間は 1 行ずつ
    assert!(md.contains("## 直近30日（2026-08-29〜2026-09-27）\n\n- 実際に記録がある範囲: 2026-08-29〜2026-09-27"), "{md}");
    assert_eq!(md.matches("## 直近").count(), 1, "{md}");
    assert!(md.contains("- 直近7日（2026-09-21〜）: API 応答 3 件、$0.61、サブの金額 15%、ヒット率 59%、文脈の p90 150,000"), "{md}");
    assert!(md.contains("- 直近90日（2026-08-15〜）: API 応答 5 件、$1.03"), "{md}");
    // ヒートマップと期間ごとの繰り返しはない
    for gone in ["よく使う時間帯", "ヒートマップ", "プロジェクト\n", "キャッシュ書き込み（5分）", "仮定の差額"] {
        assert!(!md.contains(gone), "{gone}");
    }
    assert!(md.contains("ログの範囲: 2026-08-15〜2026-09-27（API 応答 5 件）"), "{md}");
    assert!(md.contains("- API 換算額: $1.03"), "{md}");
    assert!(md.contains("- サブエージェントの金額の割合: 9%"), "{md}");
    assert!(md.contains("- キャッシュのヒット率: 37%"), "{md}");
    assert!(md.contains("- 入力側が15万トークン超の応答の割合: 0%"), "{md}");
    assert!(md.contains("| モデル | 役割 | API 応答 | 入力 | 出力 | 書き込み5分 | 書き込み1時間 | 読み出し | 文脈の p90 |"), "{md}");
    assert!(md.contains("| Opus 5.5 | Main | 2 | $0.44 | $0.06 | $0.00 | $0.32 | $0.02 | 150,000 |"), "{md}");
    // 題名の縦棒は表を崩さないよう逃がす。会話の件数は一覧の範囲を示す
    assert!(md.contains("設定画面を直す \\| 表 | 2026-09-27 12:00 | Opus 5.5 | 10% | 3 | $0.93 | 150,000 |"), "{md}");
    assert!(md.contains("期間内に応答がある 2 件のうち上位 2 件"), "{md}");
    assert!(md.contains("公開の場には貼らないでください"));
    // 末尾の 1 行にβ版の注記がある
    assert!(md.trim_end().lines().last().unwrap().contains("β版"), "{md}");
    assert!(md.contains("プラン: Claude Pro（月額 $20.00）"), "{md}");
    // 1 ページ。JSON より十分に短い
    assert!(md.len() < to_json(&doc).unwrap().len() * 2);
    // 本文の数字は JSON にある値から出ている
    assert_eq!(v["signals"]["costUsd"], 1.03);

    let md = export_markdown(&export(Lang::En), Lang::En);
    assert!(md.contains("The JSON file of the same name is authoritative"), "{md}");
    assert!(md.contains("## Last 30 days (2026-08-29 – 2026-09-27)"), "{md}");
    assert_eq!(md.matches("## Last ").count(), 1, "{md}");
    assert!(md.contains("- Last 7 days (2026-09-21 –): 3 API responses, $0.61, subagent cost 15%, hit rate 59%, context p90 150,000"), "{md}");
    assert!(md.contains("| 2026-09 (in progress) | 2026-09-01 | $1.03 | $0.00 |"), "{md}");
    assert!(md.contains("Top 2 of 2 with responses in the period"), "{md}");
    assert!(!md.contains("Busiest") && !md.contains("Hypothetical"));
}

#[test]
fn number_text() {
    assert_eq!(group(0), "0");
    assert_eq!(group(1234567), "1,234,567");
    assert_eq!(default_file_stem(now(), jst()), "c-usage-widget-20260927");
}

#[test]
fn empty_log_still_exports_a_valid_doc() {
    let doc = export_with(&[], &default_price_table(), Lang::En);
    let v = json_of(&doc);
    assert_eq!(v["scope"]["logStart"], Value::Null);
    assert_eq!(v["signals"]["costUsd"], 0.0);
    assert_eq!(v["window"]["truncated"], false);
    assert_eq!(v["sessions"]["top"], json!([]));
    assert_eq!(v["byModelRole"], json!([]));
    assert_eq!(v["signals"]["contextP90"], 0);
    assert_eq!(v["otherWindows"][0]["apiCalls"], 0);
    let md = export_markdown(&doc, Lang::En);
    assert!(md.contains("No usage in this period"), "{md}");
}

/// 書き込みの原因、圧縮、サブエージェントの種類が揃った見本（base は 2 日前）
fn evidence_records() -> (Vec<UsageRecord>, Vec<Compaction>) {
    let base = now() - Duration::days(2);
    let alpha = "/home/u/projects/alpha";
    let main = |id: &str, secs: i64, w1: u64| UsageRecord { cache_write_1h: w1, output: 100, ..rec(id, "claude-opus-5-5", base + Duration::seconds(secs), "s1", alpha, false) };
    let recs = vec![
        // 流れの最初（$0.24）
        main("m1", 0, 30_000),
        // 間隔 4000 秒で、書き込みが前の入力側 30k の半分超（$0.32）
        main("m2", 4_000, 40_000),
        // 圧縮の直後（$0.08）
        main("m3", 4_200, 10_000),
        // サブエージェント。入力 20,000（$0.04）、5 分書き込み 20,000（$0.05）
        UsageRecord {
            input: 20_000,
            cache_write_5m: 20_000,
            output: 100,
            agent_type: Some("Explore".into()),
            agent_id: Some("g1".into()),
            ..rec("x1", "claude-sonnet-5-5", base, "s1", alpha, true)
        },
    ];
    let comps = vec![Compaction { uuid: "c1".into(), session_id: "s1".into(), timestamp: base + Duration::seconds(4_100), is_sidechain: false, trigger: "auto".into(), pre_tokens: 250_000, post_tokens: Some(20_000) }];
    (recs, comps)
}

#[test]
fn cache_writes_split_by_cause_and_sum_to_the_signals_total() {
    let (recs, comps) = evidence_records();
    let v = json_of(&export_full(&recs, &comps, &default_price_table(), Lang::Ja, Some(PLAN_FEE)));
    let c = &v["cacheWrites"];
    assert_eq!(c["streamStart"]["main"], json!({"n": 1, "tokens": 30_000, "costUsd": 0.24}));
    assert_eq!(c["streamStart"]["subagent"], json!({"n": 1, "tokens": 20_000, "costUsd": 0.05}));
    assert_eq!(c["idleOverTtl"]["main"], json!({"n": 1, "tokens": 40_000, "costUsd": 0.32}));
    assert_eq!(c["afterCompact"]["main"], json!({"n": 1, "tokens": 10_000, "costUsd": 0.08}));
    assert_eq!(c["modelSwitch"]["main"]["n"], 0);
    assert_eq!(c["incrementalUsd"], 0.0);
    let causes: f64 = ["idleOverTtl", "streamStart", "modelSwitch", "afterCompact"].iter().flat_map(|k| ["main", "subagent"].map(|r| c[k][r]["costUsd"].as_f64().unwrap())).sum::<f64>() + c["incrementalUsd"].as_f64().unwrap();
    let k = &v["signals"]["costByKindUsd"];
    let writes = k["cacheWrite5m"].as_f64().unwrap() + k["cacheWrite1h"].as_f64().unwrap();
    assert!((causes - writes).abs() < 0.006, "{causes} != {writes}");
    assert!((writes - 0.69).abs() < 1e-9, "{writes}");
}

#[test]
fn compactions_subagent_types_and_start_context_reach_the_export() {
    let (recs, comps) = evidence_records();
    let doc = export_full(&recs, &comps, &default_price_table(), Lang::Ja, Some(PLAN_FEE));
    let v = json_of(&doc);
    assert_eq!(v["context"]["compactions"], json!({"count": 1, "auto": 1, "manual": 0, "preTokens": {"p50": 250_000, "max": 250_000}}));
    let s1 = &v["sessions"]["top"][0];
    assert_eq!((s1["compactions"].as_u64(), s1["idleRewriteUsd"].as_f64(), s1["outputTokens"].as_u64()), (Some(1), Some(0.32), Some(400)));
    let row = &v["bySubagentType"][0];
    assert_eq!((row["agentType"].as_str(), row["model"].as_str(), row["spawns"].as_u64(), row["apiCalls"].as_u64(), row["outputTokens"].as_u64()), (Some("Explore"), Some("claude-sonnet-5-5"), Some(1), Some(1), Some(100)));
    assert_eq!(row["callsPerSpawn"], json!({"p50": 1, "p90": 1}));
    assert_eq!(v["startContext"]["main"], json!({"p50": 30_000, "p90": 30_000, "cacheReadShare": 0.0}));
    assert_eq!(v["startContext"]["subagent"]["p50"], 40_000);
    let md = export_markdown(&doc, Lang::Ja);
    assert!(md.contains("- 圧縮: 1 回（自動 1、手動 0）、直前の文脈 p50 250,000、最大 250,000"), "{md}");
    assert!(md.contains("| 空きで TTL 切れ | $0.32 (1) | $0.00 (0) |"), "{md}");
    assert!(md.contains("| Explore | Sonnet 5.5 | 1 | 1 | $0.09 | 1/1 | $0.091 |"), "{md}");
    assert!(md.contains("流れの最初の応答の文脈 p50: メイン 30,000、サブ 40,000"), "{md}");
    let en = export_markdown(&export_full(&recs, &comps, &default_price_table(), Lang::En, Some(PLAN_FEE)), Lang::En);
    assert!(en.contains("> Read this file and propose 3-5 concrete improvements"), "{en}");
    assert!(en.contains("| Idle past TTL | $0.32 (1) | $0.00 (0) |"), "{en}");
}

#[test]
fn compaction_outside_the_window_is_not_counted_but_still_splits_flows() {
    let (recs, mut comps) = evidence_records();
    comps[0].timestamp = now() - Duration::days(40);
    let v = json_of(&export_full(&recs, &comps, &default_price_table(), Lang::Ja, Some(PLAN_FEE)));
    assert!(v["context"].get("compactions").is_none());
    assert_eq!(v["sessions"]["top"][0]["compactions"], 0);
    // 境界は m2 と m3 の間にない（40 日前）ので、m3 は incremental
    assert_eq!(v["cacheWrites"]["afterCompact"]["main"]["n"], 0);
    assert_eq!(v["cacheWrites"]["incrementalUsd"], 0.08);
}

#[test]
fn export_cost_follows_the_haiku_high_tier_like_cost_usd() {
    let prices = default_price_table();
    // 入力側 100 万トークン（10 万超）は、応答まるごと高い単価（入力 0.50、出力 2.50）
    let big = UsageRecord { input: 1_000_000, output: 100_000, ..rec("h", "claude-haiku-5-5", now(), "sh", "/home/u/projects/alpha", false) };
    let expected = crate::pricing::cost_usd(&big, &prices).unwrap();
    assert!((expected - 0.75).abs() < 1e-9);
    let v = json_of(&export_with(&[big], &prices, Lang::Ja));
    assert_eq!(v["signals"]["costUsd"].as_f64().unwrap(), round2_for_test(expected));
    assert_eq!(v["byModelRole"][0]["costUsd"]["input"], 0.5);
    assert_eq!(v["sessions"]["top"][0]["costUsd"].as_f64().unwrap(), 0.75);
    assert_eq!(v["projects"]["top"][0]["costUsd"].as_f64().unwrap(), 0.75);
    // 10 万ちょうどは低い単価
    let edge = UsageRecord { input: 100_000, ..rec("e", "claude-haiku-5-5", now(), "se", "/home/u/projects/alpha", false) };
    let v = json_of(&export_with(&[edge.clone()], &prices, Lang::Ja));
    assert_eq!(v["signals"]["costUsd"].as_f64().unwrap(), round2_for_test(crate::pricing::cost_usd(&edge, &prices).unwrap()));
    assert_eq!(v["signals"]["costUsd"], 0.01);
}

fn round2_for_test(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}
