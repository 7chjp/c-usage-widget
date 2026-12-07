//! Stats を画面用の形（金額は Money、モデル名は表示名）にする

use crate::book::{Book, TokenCounts};
use crate::breakdown::{trim_projects, ModelRoleRow, Role};
use crate::daily::calendar_rows;
use crate::heatmap::Heatmap;
use crate::model_name::display_name;
use crate::money::{savings, Money, Savings};
use crate::monthly::{current_month, recent_months, MonthRow, MonthlyBook};
use crate::pricing::PriceTable;
use crate::savings_history::{savings_history, SavingsHistory};
use crate::series::{token_series, TokenBar};
use crate::sessions::{trim_to_limit, SessionRow};
use crate::stats::{PeriodStats, Stats};
use crate::view_prefs::PeriodKey;
use chrono::{DateTime, Duration, FixedOffset, NaiveDate, Utc};
use serde::Serialize;
use std::collections::BTreeMap;

/// 月ごとの棒の数
pub const HISTORY_MONTHS: usize = 12;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelRoleView {
    pub model: String,
    pub label: String,
    pub role: Role,
    pub turns: u64,
    pub tokens: u64,
    pub cost: Option<Money>,
    pub share: Option<f64>,
    /// 種類ごとのトークン量。期間のモデル×役割の行だけに付ける（会話とプロジェクトの行は Snapshot を軽くするため省く）
    #[serde(skip_serializing_if = "Option::is_none")]
    pub kinds: Option<TokenCounts>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MixView {
    pub total_tokens: u64,
    pub subagent_share: f64,
    pub long_context_share: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectView {
    pub name: Option<String>,
    pub tokens: u64,
    pub cost: Money,
    pub has_unpriced: bool,
    /// 期間内の最後の応答の時刻（新しい順の並べ替えに使う）
    pub last_at: DateTime<Utc>,
    pub model_roles: Vec<ModelRoleView>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionView {
    pub session_id: String,
    pub started_at: DateTime<Utc>,
    pub last_at: DateTime<Utc>,
    pub lead_label: Option<String>,
    pub cost: Money,
    pub has_unpriced: bool,
    pub subagent_share: f64,
    pub turns: u64,
    /// その会話のログに残る全応答のトークン量
    pub tokens: u64,
    /// その会話のログに残る全応答のモデル×役割
    pub model_roles: Vec<ModelRoleView>,
    /// 会話の題名（利用者が付けたもの、なければ Claude Code が自動で付けたもの）
    pub title: Option<String>,
}

/// 期間のキャッシュ。ヒット率と、キャッシュで浮いた金額の内訳
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheView {
    /// 0〜1。分母が0なら0
    pub hit_rate: f64,
    /// 読み出しで浮いた分（読み出し × （入力単価 − 読み出し単価））
    pub gross_saved: Money,
    /// 書き込みの割増（入力単価より高い分）
    pub write_premium: Money,
    /// 差し引き（gross_saved − write_premium）。負なら割増のほうが大きい
    pub net_saved: Money,
    /// 単価のないモデルの応答は金額に入っていない
    pub has_unpriced: bool,
}

/// 1つの期間の画面用の値
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodView {
    /// 期間の初日。ログの最古の日より前なら画面が注記を出す
    pub from: NaiveDate,
    pub model_roles: Vec<ModelRoleView>,
    pub model_roles_unpriced: bool,
    pub mix: MixView,
    /// 期間の種類ごとのトークン量（入力、出力、キャッシュ書き込み5分と1時間、キャッシュ読み出し）
    pub token_kinds: TokenCounts,
    pub cache: CacheView,
    pub projects: Vec<ProjectView>,
    pub sessions: Vec<SessionView>,
    /// トークングラフの棒（7日は日ごと、30日と90日は週ごと、365日は月ごと）
    pub tokens: Vec<TokenBar>,
    pub token_total: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthView {
    pub month: String,
    pub from: NaiveDate,
    pub partial: bool,
    pub cost: Money,
    pub has_unpriced: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CurrentMonthView {
    #[serde(flatten)]
    pub row: MonthView,
    /// 月額が分からなければ None
    pub savings: Option<Savings>,
}

/// 稼働マスの1日分。利用があった日だけを古い順に並べる
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CalendarDayView {
    pub date: NaiveDate,
    pub tokens: u64,
    pub cost: Money,
    pub has_unpriced: bool,
}

/// 月ごとの節約額の棒の1本
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonthSavingsView {
    pub month: String,
    pub from: NaiveDate,
    pub partial: bool,
    pub saved: Money,
    pub has_unpriced: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavingsHistoryView {
    /// 今月を先頭に新しい順に最大12か月
    pub months: Vec<MonthSavingsView>,
    pub year_total: Money,
    pub all_total: Money,
    /// monthly.json にある最も古い月（"2026-08"）。「総計（8月〜）」に使う
    pub first_month: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatsView {
    pub periods: BTreeMap<PeriodKey, PeriodView>,
    /// 30d、90d、365d の時間帯ヒートマップ（[曜日（0が日曜）][時]）
    pub heatmaps: BTreeMap<PeriodKey, Heatmap>,
    pub log_start: Option<NaiveDate>,
    pub month: CurrentMonthView,
    /// 今月を含む直近12か月のうち記録のある月の API 換算額。月額が分からないプランで使う
    pub history: Vec<MonthView>,
    /// 月額が分からなければ None
    pub savings: Option<SavingsHistoryView>,
    /// 今日を含む371日のうち利用があった日。古い順
    pub calendar: Vec<CalendarDayView>,
}

pub struct StatsViewInput<'a> {
    pub stats: &'a Stats,
    /// 保存済みと突き合わせた後の月ごとの集計
    pub months: &'a MonthlyBook,
    /// 保存済みと突き合わせた後の日ごとの集計（トークングラフと稼働マスに使う）
    pub days: &'a Book,
    pub prices: &'a PriceTable,
    pub usd_jpy: f64,
    /// 会話とプロジェクトの一覧に出す件数。画面に要る分（並べ方ごとの上位この件数）だけを送る
    pub list_limit: usize,
    pub monthly_usd: Option<f64>,
    pub now: DateTime<Utc>,
    pub tz: FixedOffset,
}

fn model_role_view(m: &ModelRoleRow, usd_jpy: f64, with_kinds: bool) -> ModelRoleView {
    ModelRoleView {
        model: m.model.clone(),
        label: display_name(&m.model),
        role: m.role,
        turns: m.turns,
        tokens: m.tokens,
        cost: m.cost_usd.map(|c| Money::new(c, usd_jpy)),
        share: m.share,
        kinds: with_kinds.then_some(m.kinds),
    }
}

fn session_view(s: &SessionRow, usd_jpy: f64) -> SessionView {
    SessionView {
        session_id: s.session_id.clone(),
        started_at: s.started_at,
        last_at: s.last_at,
        lead_label: s.lead_model.as_deref().map(display_name),
        cost: Money::new(s.cost_usd, usd_jpy),
        has_unpriced: s.has_unpriced,
        subagent_share: s.subagent_share,
        turns: s.turns,
        tokens: s.tokens,
        model_roles: s.model_roles.iter().map(|m| model_role_view(m, usd_jpy, false)).collect(),
        title: s.title.clone(),
    }
}

fn period_view(p: PeriodKey, ps: &PeriodStats, days: &Book, today: NaiveDate, usd_jpy: f64, list_limit: usize) -> PeriodView {
    let r = &ps.range;
    let tokens = token_series(days, today, p);
    PeriodView {
        from: today - Duration::days(p.days() - 1),
        model_roles: r.model_roles.iter().map(|m| model_role_view(m, usd_jpy, true)).collect(),
        model_roles_unpriced: r.model_roles_unpriced,
        mix: MixView {
            total_tokens: r.mix.total_tokens,
            subagent_share: r.mix.subagent_share(),
            long_context_share: r.mix.long_context_share(),
        },
        token_kinds: r.kinds,
        cache: CacheView {
            hit_rate: r.cache.hit_rate,
            gross_saved: Money::new(r.cache.gross_saved_usd, usd_jpy),
            write_premium: Money::new(r.cache.write_premium_usd, usd_jpy),
            net_saved: Money::new(r.cache.net_saved_usd(), usd_jpy),
            has_unpriced: r.cache.has_unpriced,
        },
        projects: trim_projects(&r.projects, list_limit)
            .into_iter()
            .map(|x| ProjectView {
                name: x.name.clone(),
                tokens: x.tokens,
                cost: Money::new(x.cost_usd, usd_jpy),
                has_unpriced: x.has_unpriced,
                last_at: x.last_at,
                model_roles: x.model_roles.iter().map(|m| model_role_view(m, usd_jpy, false)).collect(),
            })
            .collect(),
        sessions: trim_to_limit(&ps.sessions, list_limit).into_iter().map(|s| session_view(s, usd_jpy)).collect(),
        token_total: tokens.iter().map(|b| b.tokens).sum(),
        tokens,
    }
}

fn month_view(r: MonthRow, usd_jpy: f64) -> MonthView {
    MonthView { month: r.month, from: r.from, partial: r.partial, cost: Money::new(r.cost_usd, usd_jpy), has_unpriced: r.has_unpriced }
}

fn savings_view(h: SavingsHistory, usd_jpy: f64) -> SavingsHistoryView {
    let first_month = h.months.last().map(|m| m.row.month.clone()).unwrap_or_default();
    SavingsHistoryView {
        months: h
            .months
            .into_iter()
            .take(HISTORY_MONTHS)
            .map(|m| MonthSavingsView {
                month: m.row.month,
                from: m.row.from,
                partial: m.row.partial,
                saved: Money::new(m.saved_usd, usd_jpy),
                has_unpriced: m.row.has_unpriced,
            })
            .collect(),
        year_total: Money::new(h.year_total_usd, usd_jpy),
        all_total: Money::new(h.all_total_usd, usd_jpy),
        first_month,
    }
}

pub fn build_stats_view(i: StatsViewInput) -> StatsView {
    let today = i.now.with_timezone(&i.tz).date_naive();
    let current = current_month(i.months, i.now, i.tz, i.prices);
    let month_savings = savings(current.cost_usd, i.monthly_usd, i.usd_jpy);
    StatsView {
        periods: i.stats.periods.iter().map(|(p, ps)| (*p, period_view(*p, ps, i.days, today, i.usd_jpy, i.list_limit))).collect(),
        heatmaps: i.stats.heatmaps.clone(),
        log_start: i.stats.log_start,
        month: CurrentMonthView { row: month_view(current, i.usd_jpy), savings: month_savings },
        history: recent_months(i.months, i.now, i.tz, i.prices, HISTORY_MONTHS)
            .into_iter()
            .map(|r| month_view(r, i.usd_jpy))
            .collect(),
        savings: savings_history(i.months, i.now, i.tz, i.prices, i.monthly_usd).map(|h| savings_view(h, i.usd_jpy)),
        calendar: calendar_rows(i.days, today, i.prices)
            .into_iter()
            .map(|r| CalendarDayView { date: r.date, tokens: r.tokens, cost: Money::new(r.cost_usd, i.usd_jpy), has_unpriced: r.has_unpriced })
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::default_price_table;
    use crate::project::default_project_roots;
    use crate::record::UsageRecord;
    use crate::stats::compute_stats;
    use crate::test_support::record;
    use chrono::TimeZone;

    fn jst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, 3, 0, 0).unwrap()
    }

    #[test]
    fn view_converts_every_period_and_the_money_history() {
        let recs = [UsageRecord {
            output: 3_000_000,
            session_id: Some("s1".into()),
            ..record("a", "claude-sonnet-5", now())
        }];
        let refs: Vec<&UsageRecord> = recs.iter().collect();
        let prices = default_price_table();
        let stats = compute_stats(&refs, now(), jst(), &prices, &default_project_roots());
        let v = build_stats_view(StatsViewInput {
            stats: &stats,
            months: &stats.months,
            days: &stats.days,
            prices: &prices,
            usd_jpy: 150.0,
            list_limit: 20,
            monthly_usd: Some(20.0),
            now: now(),
            tz: jst(),
        });
        let week = &v.periods[&PeriodKey::D7];
        assert_eq!(week.from.to_string(), "2026-09-21");
        assert_eq!(week.model_roles[0].label, "Sonnet 5");
        // Sonnet 5 の出力 300万トークン = $30 = 4,500円
        assert_eq!(week.model_roles[0].cost.as_ref().unwrap().jpy, 4_500.0);
        assert_eq!(week.sessions[0].lead_label.as_deref(), Some("Sonnet 5"));
        assert_eq!(week.sessions[0].model_roles[0].tokens, 3_000_000);
        // キャッシュを使っていない期間はヒット率0、金額も0
        assert_eq!(week.cache.hit_rate, 0.0);
        assert_eq!(week.cache.net_saved, Money { usd: 0.0, jpy: 0.0 });
        assert_eq!(week.tokens.len(), 7);
        assert_eq!(week.token_total, 3_000_000);
        assert_eq!(v.periods[&PeriodKey::D90].from.to_string(), "2026-06-30");
        // 2026-09-27 は日曜。12時台
        assert_eq!(v.heatmaps[&PeriodKey::D30][0][12], 3_000_000);
        assert_eq!(v.log_start.map(|d| d.to_string()).as_deref(), Some("2026-09-27"));
        assert_eq!(v.month.row.month, "2026-09");
        let h = v.savings.as_ref().unwrap();
        assert_eq!(h.months[0].month, "2026-09");
        assert!((h.months[0].saved.usd - 10.0).abs() < 1e-9);
        assert!((h.year_total.usd - 10.0).abs() < 1e-9);
        assert_eq!(h.first_month, "2026-09");
        assert_eq!(v.calendar[0].tokens, 3_000_000);
    }

    #[test]
    fn savings_history_view_keeps_twelve_months_but_totals_all() {
        // 2025年8月から2026年9月までの14か月
        let recs: Vec<UsageRecord> = (0..14u32)
            .map(|i| {
                let (y, m) = if i < 5 { (2025, 8 + i) } else { (2026, i - 4) };
                UsageRecord { output: 3_000_000, ..record(&format!("m{i}"), "claude-sonnet-5", Utc.with_ymd_and_hms(y, m, 10, 3, 0, 0).unwrap()) }
            })
            .collect();
        let refs: Vec<&UsageRecord> = recs.iter().collect();
        let prices = default_price_table();
        let stats = compute_stats(&refs, now(), jst(), &prices, &default_project_roots());
        let v = build_stats_view(StatsViewInput {
            stats: &stats,
            months: &stats.months,
            days: &stats.days,
            prices: &prices,
            usd_jpy: 150.0,
            list_limit: 20,
            monthly_usd: Some(20.0),
            now: now(),
            tz: jst(),
        });
        let h = v.savings.unwrap();
        // 画面の棒は2025年10月からの12か月、総計は14か月分（各 $10）
        assert_eq!(h.months.len(), 12);
        assert_eq!(h.months[11].month, "2025-10");
        assert_eq!(h.first_month, "2025-08");
        assert!((h.all_total.usd - 140.0).abs() < 1e-9);
        assert_eq!(v.history.len(), 12);
    }
}
