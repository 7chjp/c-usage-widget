use super::*;
use crate::pricing::default_price_table;
use crate::test_support::record;
use chrono::{Duration, TimeZone};

fn at(secs: i64) -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 9, 1, 0, 0, 0).unwrap() + Duration::seconds(secs)
}

/// 書き込みだけを持つ応答（read は前の文脈の大きさを作るために使う）
fn main_rec(id: &str, model: &str, secs: i64, w5: u64, w1: u64, read: u64) -> UsageRecord {
    UsageRecord { cache_write_5m: w5, cache_write_1h: w1, cache_read: read, session_id: Some("s".into()), ..record(id, model, at(secs)) }
}

fn sub_rec(id: &str, agent: &str, secs: i64, w5: u64, w1: u64, read: u64) -> UsageRecord {
    UsageRecord {
        is_sidechain: true,
        agent_id: Some(agent.into()),
        agent_type: Some("Explore".into()),
        ..main_rec(id, "claude-sonnet-5-5", secs, w5, w1, read)
    }
}

fn compaction(uuid: &str, session: &str, secs: i64, sidechain: bool) -> Compaction {
    Compaction { uuid: uuid.into(), session_id: session.into(), timestamp: at(secs), is_sidechain: sidechain, trigger: "auto".into(), pre_tokens: 300_000, post_tokens: None }
}

const OPUS: &str = "claude-opus-5-5";
const SONNET: &str = "claude-sonnet-5-5";

/// 各原因が 1 件以上ある流れの見本
fn timeline() -> Vec<UsageRecord> {
    vec![
        main_rec("m1", OPUS, 0, 0, 30_000, 0),
        main_rec("m2", OPUS, 60, 0, 5_000, 30_000),
        // 間隔 4000 秒（1 時間超）、書き込み 40k は前の入力側 35k の半分超で 2 万超
        main_rec("m3", OPUS, 4_060, 0, 40_000, 0),
        // 空きも大きいがモデルが変わっている（modelSwitch が優先）
        main_rec("m4", SONNET, 9_060, 0, 25_000, 0),
        // 圧縮の直後
        main_rec("m5", SONNET, 9_200, 0, 12_000, 0),
        // 圧縮があり、空きもモデルの変更もある（afterCompact が優先）
        main_rec("m6", OPUS, 13_200, 0, 26_000, 0),
        // 空きは超えるが書き込みが 2 万以下
        main_rec("m7", OPUS, 17_200, 0, 10_000, 0),
        // 5 分の書き込みは 300 秒を超えれば空き
        main_rec("m8", OPUS, 17_600, 30_000, 0, 0),
        // 5 分の書き込みで 200 秒は空きではない
        main_rec("m9", OPUS, 17_800, 30_000, 0, 0),
        sub_rec("s1", "a1", 0, 20_000, 0, 0),
        sub_rec("s2", "a1", 100, 3_000, 0, 20_000),
        sub_rec("s3", "a1", 500, 25_000, 0, 0),
        sub_rec("s4", "a2", 0, 0, 7_000, 0),
        // 書き込みのない応答は、数えないが前の応答にはなる
        sub_rec("s5", "a2", 10, 0, 0, 7_000),
    ]
}

fn compactions() -> Vec<Compaction> {
    vec![
        compaction("c1", "s", 9_100, false),
        compaction("c2", "s", 13_000, false),
        // 別の会話と、サブエージェントの圧縮は、s のメインの流れに効かない
        compaction("c3", "other", 30, false),
        compaction("c4", "s", 30, true),
    ]
}

fn classes(recs: &[UsageRecord]) -> Vec<(String, WriteClass)> {
    let refs: Vec<&UsageRecord> = recs.iter().collect();
    let f = flows(&refs);
    let mut v: Vec<_> = classify_writes(&f, &compactions(), &default_price_table(), &|_| true).into_iter().map(|c| (c.rec.id.clone(), c.class)).collect();
    v.sort_by(|a, b| a.0.cmp(&b.0));
    v
}

#[test]
fn each_response_gets_exactly_one_class() {
    use WriteClass::*;
    let got = classes(&timeline());
    let expected = [
        ("m1", StreamStart),
        ("m2", Incremental),
        ("m3", IdleOverTtl),
        ("m4", ModelSwitch),
        ("m5", AfterCompact),
        ("m6", AfterCompact),
        ("m7", Incremental),
        ("m8", IdleOverTtl),
        ("m9", Incremental),
        ("s1", StreamStart),
        ("s2", Incremental),
        ("s3", IdleOverTtl),
        ("s4", StreamStart),
    ];
    let expected: Vec<(String, WriteClass)> = expected.into_iter().map(|(i, c)| (i.to_string(), c)).collect();
    assert_eq!(got, expected);
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

#[test]
fn class_totals_and_their_sum_equal_the_cache_write_total() {
    let recs = timeline();
    let refs: Vec<&UsageRecord> = recs.iter().collect();
    let prices = default_price_table();
    let f = flows(&refs);
    let w = summarize_writes(&classify_writes(&f, &compactions(), &prices, &|_| true));
    // m3 40k × $8 + m8 30k × $5
    assert_eq!((w.idle_over_ttl.main.n, w.idle_over_ttl.main.tokens), (2, 70_000));
    close(w.idle_over_ttl.main.cost_usd, 0.32 + 0.15);
    assert_eq!((w.idle_over_ttl.subagent.n, w.idle_over_ttl.subagent.tokens), (1, 25_000));
    close(w.idle_over_ttl.subagent.cost_usd, 25_000.0 * 2.5 / 1e6);
    assert_eq!((w.stream_start.main.n, w.stream_start.subagent.n, w.stream_start.subagent.tokens), (1, 2, 27_000));
    close(w.stream_start.main.cost_usd, 0.24);
    assert_eq!((w.model_switch.main.n, w.model_switch.subagent.n), (1, 0));
    close(w.model_switch.main.cost_usd, 0.10);
    assert_eq!((w.after_compact.main.n, w.after_compact.main.tokens), (2, 38_000));
    close(w.after_compact.main.cost_usd, 0.048 + 0.208);
    close(w.incremental_usd, 0.04 + 0.08 + 0.15 + 3_000.0 * 2.5 / 1e6);
    // 全原因の合計は、書き込みの金額の合計（応答ごとに単価から独立に計算）
    let expected: f64 = recs
        .iter()
        .map(|r| {
            let p = &prices[&r.model];
            (r.cache_write_5m as f64 * p.cache_write_5m + r.cache_write_1h as f64 * p.cache_write_1h) / 1e6
        })
        .sum();
    close(w.total_usd(), expected);
}

#[test]
fn only_responses_in_the_window_are_classified_but_older_ones_are_previous() {
    let recs = timeline();
    let refs: Vec<&UsageRecord> = recs.iter().collect();
    let f = flows(&refs);
    // m3 より前は期間の外。m3 は前の応答（m2）との関係で idleOverTtl になる
    let items = classify_writes(&f, &compactions(), &default_price_table(), &|r| r.timestamp >= at(4_000) && !r.is_sidechain);
    let mut ids: Vec<&str> = items.iter().map(|c| c.rec.id.as_str()).collect();
    ids.sort();
    assert_eq!(ids, ["m3", "m4", "m5", "m6", "m7", "m8", "m9"]);
    assert!(items.iter().any(|c| c.rec.id == "m3" && c.class == WriteClass::IdleOverTtl));
}

#[test]
fn rounded_costs_have_two_decimals() {
    let mut w = CacheWrites::default();
    w.idle_over_ttl.main.cost_usd = 1.23456;
    w.incremental_usd = 0.004;
    let r = w.rounded();
    assert_eq!((r.idle_over_ttl.main.cost_usd, r.incremental_usd), (1.23, 0.0));
}

fn typed(id: &str, kind: Option<&str>, agent: Option<&str>, model: &str, output: u64) -> UsageRecord {
    UsageRecord {
        is_sidechain: true,
        agent_type: kind.map(String::from),
        agent_id: agent.map(String::from),
        output,
        session_id: Some("s".into()),
        ..record(id, model, at(0))
    }
}

#[test]
fn nine_types_keep_seven_rows_and_aggregate_the_rest_into_other() {
    let mut recs = Vec::new();
    // t0（最安）は起動 2 つで 3 応答、t1 は起動 1 つ。残りは金額が増える
    recs.push(typed("a", Some("t0"), Some("g1"), SONNET, 600));
    recs.push(typed("b", Some("t0"), Some("g1"), SONNET, 600));
    recs.push(typed("c", Some("t0"), Some("g2"), SONNET, 600));
    recs.push(typed("d", Some("t1"), Some("g3"), SONNET, 1_200));
    for i in 2..9u64 {
        recs.push(typed(&format!("x{i}"), Some(&format!("t{i}")), Some(&format!("g{}", 10 + i)), SONNET, 1_000 * (i + 1)));
    }
    let refs: Vec<&UsageRecord> = recs.iter().collect();
    let rows = by_subagent_type(refs.into_iter(), &default_price_table());
    assert_eq!(rows.len(), SUBAGENT_ROWS);
    let other = rows.last().unwrap();
    assert_eq!((other.agent_type.as_str(), other.model.as_str()), ("other", "other"));
    // t0 の起動 g1、g2 と t1 の g3
    assert_eq!((other.spawns, other.api_calls, other.output_tokens), (3, 4, 3_000));
    close(other.cost_usd, 0.03);
    assert_eq!(other.calls_per_spawn, CallsPerSpawn { p50: 1, p90: 2 });
    // 並びは金額の降順（other を除く）
    assert_eq!(rows[0].agent_type, "t8");
    assert_eq!(rows[SUBAGENT_ROWS - 2].agent_type, "t2");
}

#[test]
fn spawns_are_distinct_agent_ids_and_missing_type_is_unknown() {
    let recs = vec![
        typed("a", None, Some("g1"), SONNET, 100),
        typed("b", None, Some("g1"), SONNET, 100),
        typed("c", None, Some("g1"), SONNET, 100),
        typed("d", None, Some("g2"), SONNET, 100),
        typed("e", Some("Explore"), Some("g3"), OPUS, 100),
        // 主の応答は数えない
        UsageRecord { output: 999, ..record("main", SONNET, at(0)) },
    ];
    let rows = by_subagent_type(recs.iter(), &default_price_table());
    assert_eq!(rows.len(), 2);
    let unknown = rows.iter().find(|r| r.agent_type == "unknown").unwrap();
    assert_eq!((unknown.spawns, unknown.api_calls, unknown.output_tokens), (2, 4, 400));
    // 起動ごとの応答数は [1, 3]
    assert_eq!(unknown.calls_per_spawn, CallsPerSpawn { p50: 1, p90: 3 });
    let explore = rows.iter().find(|r| r.agent_type == "Explore").unwrap();
    assert_eq!((explore.model.as_str(), explore.spawns), (OPUS, 1));
}

#[test]
fn start_context_uses_the_first_response_of_each_flow() {
    let recs = timeline();
    let refs: Vec<&UsageRecord> = recs.iter().collect();
    let f = flows(&refs);
    let c = start_context(&f, &|_| true);
    // メインの流れは s の 1 つ（最初は m1: 30,000、読み出し 0）
    assert_eq!((c.main.p50, c.main.p90, c.main.cache_read_share), (30_000, 30_000, 0.0));
    // サブは a1（s1: 20,000）と a2（s4: 7,000）
    assert_eq!((c.subagent.p50, c.subagent.p90), (7_000, 20_000));
    // 流れの最初が期間の外なら数えない
    let c = start_context(&f, &|r| r.timestamp > at(1));
    assert_eq!((c.main.p50, c.subagent.p50), (0, 0));
}

#[test]
fn compaction_stats_omit_when_empty() {
    assert_eq!(compaction_stats(&[]), None);
    let a = Compaction { pre_tokens: 200_000, ..compaction("a", "s", 0, false) };
    let b = Compaction { pre_tokens: 700_000, trigger: "manual".into(), ..compaction("b", "s", 0, false) };
    let s = compaction_stats(&[&a, &b]).unwrap();
    assert_eq!((s.count, s.auto, s.manual, s.pre_tokens), (2, 1, 1, PreTokens { p50: 200_000, max: 700_000 }));
}
