use crate::aggregate::{Aggregate, DailyTokens};
use crate::book::Book;
use crate::config::{Currency, Language, SectionKey, Theme};
use crate::locale::{Cur, Lang};
use crate::model_name::display_name;
use crate::money::Money;
use crate::monthly::MonthlyBook;
use crate::pace::{predict, Pace};
use crate::plan::PlanInfo;
use crate::pricing::PriceTable;
use crate::quota::{display_percent, usage_level, QuotaIssue, QuotaSource, QuotaWindow, UsageLevel, WindowKind};
use crate::stats::Stats;
use crate::stats_view::{build_stats_view, StatsView, StatsViewInput};
use crate::view_prefs::{ListSort, SessionSort, ModelSort, Periods, Tabs};
use chrono::{DateTime, FixedOffset, Utc};
use serde::Serialize;
use std::collections::BTreeMap;

/// 読んでいるログの場所の種類
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceKind {
    Windows,
    Wsl,
    /// 設定の extraLogRoots で足した場所
    Extra,
}

/// その場所を読めているか
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SourceStatus {
    Read,
    /// フォルダがない、または読めない
    Missing,
    /// WSL が止まっているので読んでいない
    Stopped,
}

/// 設定画面に出す、ログを読んでいる場所
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LogSource {
    pub kind: SourceKind,
    pub path: String,
    pub status: SourceStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Note {
    WslStopped,
    ConfigInvalid,
    /// monthly.json が壊れているので今月だけを表示している
    MonthlyInvalid,
    /// daily.json が壊れているので、ログから計算できる日だけで稼働マスを描いている
    DailyInvalid,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowView {
    pub kind: WindowKind,
    /// 表示用の使用率（0〜100）。数字、バー、リング、ブロック数、色、トレイはすべてこの値を使う
    pub display_percent: f64,
    pub level: UsageLevel,
    /// 分からなければ null（画面はリセットの文言を出さない）
    pub resets_at: Option<DateTime<Utc>>,
    pub pace: Pace,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct QuotaView {
    pub windows: Vec<WindowView>,
    /// 値を得た時刻。statusline のときは Claude Code から最後に届いた時刻
    pub fetched_at: Option<DateTime<Utc>>,
    /// Some のとき windows は前回取得できた値
    pub issue: Option<QuotaIssue>,
    pub source: QuotaSource,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelTurnView {
    pub model: String,
    pub label: String,
    pub turns: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsageView {
    pub daily: Vec<DailyTokens>,
    pub week_total: u64,
    pub retained_total: u64,
    pub model_turns: Vec<ModelTurnView>,
    pub week_cost_usd: f64,
    /// 第4版の画面は読まない（フッターの API 換算額を消したため）。互換のために残す
    pub week_cost: Money,
    pub has_unpriced: bool,
    pub scanned_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    /// "Claude Pro" の形の表示名
    pub plan: Option<String>,
    pub theme: Theme,
    pub accent_color: Option<String>,
    /// 判定済みの言語と通貨。画面とトレイが同じ値を使う
    pub language: Lang,
    pub currency: Cur,
    /// 設定メニューで選択中を示すための、解決前の設定値
    pub language_setting: Language,
    pub currency_setting: Currency,
    /// パネルの幅（論理 px）。稼働マスの週数とターン数の列を決める
    pub panel_width: f64,
    /// パネルの背景の不透明度（0.4〜1.0）
    pub opacity: f64,
    /// 差し替えたグラフ（--main）、強調（--sub）、背景の色（"#rrggbb"）。null なら配色のまま
    pub custom_accent: Option<String>,
    pub custom_sub: Option<String>,
    pub custom_background: Option<String>,
    pub log_interval_secs: u64,
    pub quota_interval_secs: u64,
    pub quota: QuotaView,
    /// ログイン情報を読む設定か、初回のお知らせを見せたか
    pub use_login_token: bool,
    pub token_notice_shown: bool,
    /// 枠の欄を出す設定か
    pub show_quota: bool,
    pub usage: UsageView,
    pub stats: StatsView,
    pub sections: BTreeMap<SectionKey, bool>,
    /// 欄ごとに選んでいるタブ
    pub tabs: Tabs,
    /// 欄ごとの期間
    pub periods: Periods,
    /// モデル×役割の並べ替え
    pub model_sort: ModelSort,
    /// 会話とプロジェクトの一覧の並べ方
    pub session_sort: SessionSort,
    pub project_sort: ListSort,
    /// 会話とプロジェクトの一覧に出す件数（1〜20）
    pub list_limit: u64,
    pub pinned: bool,
    pub always_on_top: bool,
    pub notes: Vec<Note>,
    pub sources: Vec<LogSource>,
    pub generated_at: DateTime<Utc>,
}

impl Snapshot {
    /// 5時間枠の表示用の使用率
    pub fn five_hour_used(&self) -> Option<f64> {
        self.quota
            .windows
            .iter()
            .find(|w| w.kind == WindowKind::FiveHour)
            .map(|w| w.display_percent)
    }
}

pub struct SnapshotInput<'a> {
    pub plan: Option<PlanInfo>,
    /// 設定の planMonthlyUsd。Some ならプランの既定の月額より優先する
    pub plan_monthly_usd: Option<f64>,
    pub usd_jpy: f64,
    pub prices: &'a PriceTable,
    pub tz: FixedOffset,
    pub stats: &'a Stats,
    /// 保存済みと突き合わせた後の月ごとの集計
    pub months: &'a MonthlyBook,
    /// 保存済みと突き合わせた後の日ごとの集計
    pub days: &'a Book,
    pub language: Lang,
    pub currency: Cur,
    pub language_setting: Language,
    pub currency_setting: Currency,
    pub panel_width: f64,
    pub opacity: f64,
    pub custom_accent: Option<String>,
    pub custom_sub: Option<String>,
    pub custom_background: Option<String>,
    pub log_interval_secs: u64,
    pub quota_interval_secs: u64,
    pub sections: BTreeMap<SectionKey, bool>,
    pub tabs: Tabs,
    pub periods: Periods,
    pub model_sort: ModelSort,
    pub session_sort: SessionSort,
    pub project_sort: ListSort,
    pub list_limit: u64,
    pub pinned: bool,
    pub always_on_top: bool,
    pub theme: Theme,
    pub accent_color: Option<String>,
    pub quota_windows: &'a [QuotaWindow],
    pub quota_fetched_at: Option<DateTime<Utc>>,
    pub quota_issue: Option<QuotaIssue>,
    pub quota_source: QuotaSource,
    pub use_login_token: bool,
    pub token_notice_shown: bool,
    pub show_quota: bool,
    pub aggregate: Aggregate,
    pub scanned_at: Option<DateTime<Utc>>,
    pub notes: Vec<Note>,
    pub sources: Vec<LogSource>,
    pub now: DateTime<Utc>,
}

pub fn build_snapshot(input: SnapshotInput) -> Snapshot {
    let windows = input
        .quota_windows
        .iter()
        .map(|w| {
            let p = display_percent(w.used_percent);
            WindowView { kind: w.kind, display_percent: p, level: usage_level(p), resets_at: w.resets_at, pace: predict(w, input.now) }
        })
        .collect();
    let agg = input.aggregate;
    let model_turns = agg
        .model_turns
        .into_iter()
        .map(|m| ModelTurnView { label: display_name(&m.model), model: m.model, turns: m.turns })
        .collect();
    let monthly_usd = input.plan_monthly_usd.or(input.plan.as_ref().and_then(|p| p.monthly_usd));
    let stats = build_stats_view(StatsViewInput {
        stats: input.stats,
        months: input.months,
        days: input.days,
        prices: input.prices,
        usd_jpy: input.usd_jpy,
        list_limit: input.list_limit as usize,
        monthly_usd,
        now: input.now,
        tz: input.tz,
    });
    Snapshot {
        plan: input.plan.map(|p| p.name),
        theme: input.theme,
        accent_color: input.accent_color,
        language: input.language,
        currency: input.currency,
        language_setting: input.language_setting,
        currency_setting: input.currency_setting,
        panel_width: input.panel_width,
        opacity: input.opacity,
        custom_accent: input.custom_accent,
        custom_sub: input.custom_sub,
        custom_background: input.custom_background,
        log_interval_secs: input.log_interval_secs,
        quota_interval_secs: input.quota_interval_secs,
        quota: QuotaView { windows, fetched_at: input.quota_fetched_at, issue: input.quota_issue, source: input.quota_source },
        use_login_token: input.use_login_token,
        token_notice_shown: input.token_notice_shown,
        show_quota: input.show_quota,
        usage: UsageView {
            daily: agg.daily,
            week_total: agg.week_total,
            retained_total: agg.retained_total,
            model_turns,
            week_cost_usd: agg.week_cost_usd,
            week_cost: Money::new(agg.week_cost_usd, input.usd_jpy),
            has_unpriced: agg.has_unpriced,
            scanned_at: input.scanned_at,
        },
        stats,
        sections: input.sections,
        tabs: input.tabs,
        periods: input.periods,
        model_sort: input.model_sort,
        session_sort: input.session_sort,
        project_sort: input.project_sort,
        list_limit: input.list_limit,
        pinned: input.pinned,
        always_on_top: input.always_on_top,
        notes: input.notes,
        sources: input.sources,
        generated_at: input.now,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::aggregate::aggregate;
    use crate::config::{default_sections, Currency, Language};
    use crate::locale::{Cur, Lang};
    use crate::plan::detect_plan;
    use crate::pricing::default_price_table;
    use crate::project::default_project_roots;
    use crate::quota::{QuotaSource, QuotaWindow, WindowKind};
    use crate::stats::compute_stats;
    use chrono::{Duration, FixedOffset, TimeZone, Utc};
    use std::sync::OnceLock;

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, 3, 0, 0).unwrap()
    }

    fn jst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    fn prices() -> &'static PriceTable {
        static P: OnceLock<PriceTable> = OnceLock::new();
        P.get_or_init(default_price_table)
    }

    fn rec() -> crate::record::UsageRecord {
        crate::record::UsageRecord {
            output: 5,
            is_sidechain: true,
            session_id: Some("s1".into()),
            cwd: Some("/home/u/work/projects/alpha".into()),
            ..crate::test_support::record("m", "claude-opus-5-5", now())
        }
    }

    fn stats() -> &'static Stats {
        static S: OnceLock<Stats> = OnceLock::new();
        S.get_or_init(|| compute_stats(&[&rec()], now(), jst(), prices(), &default_project_roots()))
    }

    fn input(windows: &[QuotaWindow], issue: Option<QuotaIssue>) -> SnapshotInput<'_> {
        let tz = jst();
        let rec = rec();
        SnapshotInput {
            plan: Some(detect_plan("pro", Some("default_claude_ai"))),
            plan_monthly_usd: None,
            usd_jpy: 150.0,
            prices: prices(),
            tz,
            stats: stats(),
            months: &stats().months,
            days: &stats().days,
            language: Lang::Ja,
            currency: Cur::Jpy,
            language_setting: Language::Auto,
            currency_setting: Currency::Auto,
            panel_width: 300.0,
            opacity: 0.8,
            custom_accent: Some("#ff3cac".into()),
            custom_sub: Some("#3ae6ff".into()),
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
            theme: Theme::Graphite,
            accent_color: None,
            quota_windows: windows,
            quota_fetched_at: Some(now()),
            quota_issue: issue,
            quota_source: QuotaSource::Token,
            use_login_token: true,
            token_notice_shown: true,
            show_quota: true,
            aggregate: aggregate([&rec], now(), tz, &default_price_table()),
            scanned_at: Some(now()),
            notes: vec![Note::WslStopped],
            sources: vec![LogSource { kind: SourceKind::Wsl, path: "Ubuntu".into(), status: SourceStatus::Stopped }],
            now: now(),
        }
    }

    #[test]
    fn display_percent_is_clamped_used_with_level() {
        let ws = [
            QuotaWindow { kind: WindowKind::FiveHour, used_percent: 38.0, resets_at: Some(now() + Duration::hours(2)) },
            QuotaWindow { kind: WindowKind::SevenDay, used_percent: 104.0, resets_at: Some(now() + Duration::days(2)) },
        ];
        let s = build_snapshot(input(&ws, None));
        assert_eq!(s.quota.windows[0].display_percent, 38.0);
        assert_eq!(s.quota.windows[0].level, UsageLevel::Normal);
        assert_eq!(s.quota.windows[1].display_percent, 100.0);
        assert_eq!(s.quota.windows[1].level, UsageLevel::Critical);
        assert_eq!(s.five_hour_used(), Some(38.0));
    }

    #[test]
    fn labels_models_and_capitalizes_plan() {
        let s = build_snapshot(input(&[], Some(QuotaIssue::TokenExpired)));
        assert_eq!(s.usage.model_turns[0].label, "Opus 5.5");
        assert_eq!(s.plan.as_deref(), Some("Claude Pro"));
        assert_eq!(s.five_hour_used(), None);
    }

    #[test]
    fn json_matches_ui_contract() {
        let ws = [QuotaWindow { kind: WindowKind::FiveHour, used_percent: 10.0, resets_at: Some(now() + Duration::hours(1)) }];
        let v = serde_json::to_value(build_snapshot(input(&ws, Some(QuotaIssue::NetworkError)))).unwrap();
        assert_eq!(v["quota"]["windows"][0]["kind"], "fiveHour");
        assert_eq!(v["quota"]["windows"][0]["displayPercent"], 10.0);
        assert_eq!(v["quota"]["windows"][0]["level"], "normal");
        assert!(v["quota"]["windows"][0].get("remainingPercent").is_none());
        assert_eq!(v["quota"]["windows"][0]["pace"]["status"], "onTrack");
        assert_eq!(v["quota"]["issue"], "networkError");
        assert_eq!(v["usage"]["daily"][6]["date"], "2026-09-27");
        assert!(v["usage"]["weekCostUsd"].is_number());
        assert_eq!(v["usage"]["modelTurns"][0]["label"], "Opus 5.5");
        assert_eq!(v["notes"][0], "wslStopped");
        assert_eq!((v["sources"][0]["kind"].as_str(), v["sources"][0]["status"].as_str()), (Some("wsl"), Some("stopped")));
        assert_eq!(v["theme"], "graphite");
        assert_eq!((v["customAccent"].as_str(), v["customSub"].as_str(), v["customBackground"].is_null()), (Some("#ff3cac"), Some("#3ae6ff"), true));
    }

    #[test]
    fn unknown_reset_time_is_null_without_pace() {
        let ws = [QuotaWindow { kind: WindowKind::FiveHour, used_percent: 0.0, resets_at: None }];
        let v = serde_json::to_value(build_snapshot(input(&ws, None))).unwrap();
        assert!(v["quota"]["windows"][0]["resetsAt"].is_null());
        assert_eq!(v["quota"]["windows"][0]["displayPercent"], 0.0);
        assert_eq!(v["quota"]["windows"][0]["pace"]["status"], "tooEarly");
    }

    /// 第2版の項目。第4版では stats.periods["7d"] の下と stats.heatmaps["30d"] に移った
    #[test]
    fn json_matches_v2_ui_contract() {
        let v = serde_json::to_value(build_snapshot(input(&[], None))).unwrap();
        assert_eq!(v["plan"], "Claude Pro");
        assert_eq!(v["pinned"], false);
        assert_eq!(v["alwaysOnTop"], true);
        assert_eq!(v["sections"]["activity"], true);
        assert_eq!(v["sections"]["money"], true);
        assert!(v["usage"]["weekCost"]["usd"].is_number());
        assert!(v["usage"]["weekCost"]["jpy"].is_number());
        let st = &v["stats"];
        let wk = &st["periods"]["7d"];
        assert_eq!(wk["modelRoles"][0]["label"], "Opus 5.5");
        assert_eq!(wk["modelRoles"][0]["role"], "subagent");
        assert!(wk["modelRoles"][0]["cost"]["jpy"].is_number());
        assert!(wk["modelRoles"][0]["share"].is_number());
        assert_eq!(wk["modelRolesUnpriced"], false);
        assert!(wk["mix"]["totalTokens"].is_number());
        assert_eq!(wk["mix"]["subagentShare"], 1.0);
        assert!(wk["mix"]["longContextShare"].is_number());
        assert_eq!(wk["projects"][0]["name"], "alpha");
        assert!(wk["projects"][0]["cost"]["usd"].is_number());
        assert_eq!(wk["projects"][0]["hasUnpriced"], false);
        assert_eq!(wk["sessions"][0]["sessionId"], "s1");
        assert!(wk["sessions"][0]["startedAt"].is_string());
        assert!(wk["sessions"][0]["lastAt"].is_string());
        assert_eq!(wk["sessions"][0]["leadLabel"], serde_json::Value::Null);
        assert_eq!(wk["sessions"][0]["subagentShare"], 1.0);
        assert_eq!(wk["sessions"][0]["turns"], 1);
        assert_eq!(st["month"]["month"], "2026-09");
        assert_eq!(st["month"]["from"], "2026-09-27");
        assert_eq!(st["month"]["partial"], true);
        assert!(st["month"]["cost"]["jpy"].is_number());
        assert_eq!(st["month"]["hasUnpriced"], false);
        assert_eq!(st["month"]["savings"]["monthly"]["usd"], 20.0);
        assert!(st["month"]["savings"]["diff"]["jpy"].is_number());
        assert!(st["month"]["savings"].get("ratio").is_none());
        assert_eq!(st["month"]["savings"]["ahead"], false);
        assert_eq!(st["history"][0]["month"], "2026-09");
        assert_eq!(st["heatmaps"]["30d"].as_array().unwrap().len(), 7);
        assert_eq!(st["heatmaps"]["30d"][0].as_array().unwrap().len(), 24);
        assert_eq!(serde_json::to_value(Note::MonthlyInvalid).unwrap(), "monthlyInvalid");
    }

    #[test]
    fn configured_monthly_overrides_plan_and_unknown_plan_has_no_savings() {
        let mut i = input(&[], None);
        // 見本の今月は Opus 5.5 の出力5トークン = $0.0001
        i.plan_monthly_usd = Some(0.00001);
        assert!(build_snapshot(i).stats.month.savings.unwrap().ahead);
        let mut i = input(&[], None);
        i.plan = Some(detect_plan("max", Some("unknown_tier")));
        let s = build_snapshot(i);
        assert_eq!(s.plan.as_deref(), Some("Claude Max"));
        assert_eq!(s.stats.month.savings, None);
        assert_eq!(s.stats.savings, None);
    }

    /// Money は usd と jpy の2つの数値だけを持つ（第2版の円の文字列の項目は廃止）
    fn assert_money(m: &serde_json::Value, at: &str) {
        let o = m.as_object().unwrap_or_else(|| panic!("{at} が Money の形でない: {m}"));
        assert_eq!(o.len(), 2, "{at} のキーは usd と jpy だけ");
        assert!(o["usd"].is_number(), "{at}.usd");
        assert!(o["jpy"].is_number(), "{at}.jpy");
    }

    /// 第3版の項目。モデル×役割などは stats.periods["7d"] の下に移った
    #[test]
    fn json_matches_v3_ui_contract() {
        let v = serde_json::to_value(build_snapshot(input(&[], None))).unwrap();
        assert_eq!(v["language"], "ja");
        assert_eq!(v["currency"], "jpy");
        assert_eq!(v["languageSetting"], "auto");
        assert_eq!(v["currencySetting"], "auto");
        assert_eq!(v["panelWidth"], 300.0);
        assert_eq!(v["sections"]["breakdown"], true);
        let st = &v["stats"];
        let wk = &st["periods"]["7d"];
        assert_eq!(st["calendar"][0]["date"], "2026-09-27");
        assert_eq!(st["calendar"][0]["tokens"], 5);
        assert_eq!(st["calendar"][0]["hasUnpriced"], false);
        assert_money(&st["calendar"][0]["cost"], "stats.calendar[0].cost");
        assert_money(&v["usage"]["weekCost"], "usage.weekCost");
        assert_money(&wk["modelRoles"][0]["cost"], "stats.periods.7d.modelRoles[0].cost");
        assert_money(&wk["projects"][0]["cost"], "stats.periods.7d.projects[0].cost");
        assert_money(&wk["sessions"][0]["cost"], "stats.periods.7d.sessions[0].cost");
        assert_money(&st["month"]["cost"], "stats.month.cost");
        assert_money(&st["month"]["savings"]["monthly"], "stats.month.savings.monthly");
        assert_money(&st["month"]["savings"]["diff"], "stats.month.savings.diff");
        assert_money(&st["history"][0]["cost"], "stats.history[0].cost");
        // jpy は usd × usdJpy（丸めない）
        assert_eq!(st["month"]["cost"]["jpy"], st["month"]["cost"]["usd"].as_f64().unwrap() * 150.0);
        assert_eq!(serde_json::to_value(Note::DailyInvalid).unwrap(), "dailyInvalid");
    }

    #[test]
    fn json_matches_v4_ui_contract() {
        let ws = [QuotaWindow { kind: WindowKind::FiveHour, used_percent: 104.0, resets_at: Some(now() + Duration::hours(1)) }];
        let v = serde_json::to_value(build_snapshot(input(&ws, None))).unwrap();
        assert_eq!(v["quota"]["windows"][0]["displayPercent"], 100.0);
        assert_eq!(v["opacity"], 0.8);
        assert_eq!(v["theme"], "graphite");
        assert!(v.get("showProjects").is_none());
        assert_eq!(v["quota"]["windows"][0]["level"], "critical");
        assert_eq!(v["sections"].as_object().unwrap().len(), 4);
        assert_eq!(v["tabs"]["activity"], "daily");
        assert_eq!(v["tabs"]["breakdown"], "models");
        assert_eq!(v["periods"]["daily"], "7d");
        assert_eq!(v["periods"]["hourly"], "30d");
        assert_eq!(v["periods"]["breakdown"], "7d");
        assert_eq!(v["periods"]["cache"], "30d");
        assert_eq!(v["sections"]["cache"], true);
        assert_eq!(v["modelSort"]["key"], "cost");
        assert_eq!(v["modelSort"]["desc"], true);
        assert_eq!((v["sessionSort"].as_str(), v["projectSort"].as_str(), v["listLimit"].as_u64()), (Some("recent"), Some("cost"), Some(5)));
        assert!(v["stats"]["periods"]["7d"]["sessions"][0]["tokens"].is_number());
        assert!(v["stats"]["periods"]["7d"]["projects"][0]["lastAt"].is_string());
        let wk = &v["stats"]["periods"]["7d"];
        assert_eq!(wk["tokenKinds"]["output"], 5);
        assert_eq!(wk["tokenKinds"]["cacheWrite5m"], 0);
        assert_eq!(wk["modelRoles"][0]["kinds"]["output"], 5);
        assert!(wk["modelRoles"][0]["kinds"]["cacheWrite1h"].is_number());
        // 会話とプロジェクトの中のモデル×役割には種類ごとの量を付けない
        assert!(wk["sessions"][0]["modelRoles"][0].get("kinds").is_none());
        assert!(wk["projects"][0]["modelRoles"][0].get("kinds").is_none());
        let st = &v["stats"];
        assert_eq!(st["periods"].as_object().unwrap().len(), 4);
        let m = &st["periods"]["30d"];
        assert_eq!(m["from"], "2026-08-29");
        assert_eq!(m["modelRoles"][0]["label"], "Opus 5.5");
        assert_eq!(m["modelRoles"][0]["turns"], 1);
        assert_eq!(m["modelRoles"][0]["tokens"], 5);
        assert_eq!(m["mix"]["subagentShare"], 1.0);
        assert_eq!(m["sessions"][0]["modelRoles"][0]["role"], "subagent");
        assert_money(&m["sessions"][0]["modelRoles"][0]["cost"], "stats.periods.30d.sessions[0].modelRoles[0].cost");
        // 題名のキーは、題名がない会話でも null で必ず出る
        assert!(m["sessions"][0].as_object().unwrap().contains_key("title"));
        assert!(m["sessions"][0]["modelRoles"][0]["label"].is_string());
        assert!(m["sessions"][0]["modelRoles"][0]["tokens"].is_number());
        // 8/29（土）の1日だけの棒、8/30、9/6、9/13、9/20、9/27 から始まる週の棒
        assert_eq!(m["tokens"].as_array().unwrap().len(), 6);
        assert_eq!(m["tokens"][0]["start"], "2026-08-29");
        assert_eq!(m["tokens"][0]["end"], "2026-08-29");
        assert_eq!(m["tokens"][5]["start"], "2026-09-27");
        assert_eq!(m["tokens"][5]["tokens"], 5);
        assert_eq!(m["tokenTotal"], 5);
        assert_eq!(st["periods"]["7d"]["tokens"].as_array().unwrap().len(), 7);
        assert_eq!(st["periods"]["90d"]["from"], "2026-06-30");
        assert_eq!(st["heatmaps"]["90d"].as_array().unwrap().len(), 7);
        assert_eq!(st["periods"]["365d"]["from"], "2025-09-28");
        assert_eq!(st["heatmaps"]["365d"].as_array().unwrap().len(), 7);
        assert_eq!(st["heatmaps"]["7d"], serde_json::Value::Null);
        assert_eq!(st["logStart"], "2026-09-27");
        let sv = &st["savings"];
        assert_eq!(sv["months"][0]["month"], "2026-09");
        assert_eq!(sv["months"][0]["from"], "2026-09-27");
        assert_eq!(sv["months"][0]["partial"], true);
        assert_eq!(sv["months"][0]["hasUnpriced"], false);
        assert_money(&sv["months"][0]["saved"], "stats.savings.months[0].saved");
        assert_eq!(sv["months"][0]["saved"]["usd"], 0.0);
        assert_money(&sv["yearTotal"], "stats.savings.yearTotal");
        assert_money(&sv["allTotal"], "stats.savings.allTotal");
        assert_eq!(sv["firstMonth"], "2026-09");
    }
}
