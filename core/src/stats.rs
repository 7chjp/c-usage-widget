use crate::book::Book;
use crate::breakdown::{range_stats, RangeStats};
use crate::daily::compute_days;
use crate::heatmap::{heatmap, Heatmap};
use crate::monthly::{compute_months, MonthlyBook};
use crate::pricing::PriceTable;
use crate::record::UsageRecord;
use crate::series::oldest_log_day;
use crate::candidates::CANDIDATES_PER_KEY;
use crate::sessions::{session_candidates, SessionRow};
use crate::view_prefs::PeriodKey;
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use std::collections::{BTreeMap, HashMap};

/// 時間帯ヒートマップを計算する期間。7日の時間帯は1か月として描く
pub const HEATMAP_PERIODS: [PeriodKey; 3] = [PeriodKey::D30, PeriodKey::D90, PeriodKey::D365];

/// 1つの期間の集計
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PeriodStats {
    pub range: RangeStats,
    /// 期間内に応答がある会話の候補（新しい順、金額順、トークン順のそれぞれ上位20件の和集合）。最後の応答の新しい順
    pub sessions: Vec<SessionRow>,
}

/// 走査のたびにログから計算する集計。4つの期間をすべて計算し、画面は選ばれた期間を使う
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Stats {
    pub periods: BTreeMap<PeriodKey, PeriodStats>,
    pub heatmaps: BTreeMap<PeriodKey, Heatmap>,
    /// ログに残る最も古い応答の暦日
    pub log_start: Option<NaiveDate>,
    /// ログから計算した月ごとの集計。保存済みとの突き合わせ前
    pub months: MonthlyBook,
    /// ログから計算した日ごとの集計。保存済みとの突き合わせ前
    pub days: Book,
}

/// compute_stats の結果が変わりうる入力のうち、ログの中身以外のもの。前回の計算と同じなら、
/// 新しく読んだログがない限り計算し直さなくてよい
#[derive(Debug, Clone, PartialEq)]
pub struct StatsInputs {
    pub today: NaiveDate,
    pub tz: FixedOffset,
    pub prices: PriceTable,
    pub roots: Vec<String>,
}

impl StatsInputs {
    pub fn new(now: DateTime<Utc>, tz: FixedOffset, prices: &PriceTable, roots: &[String]) -> Self {
        Self { today: now.with_timezone(&tz).date_naive(), tz, prices: prices.clone(), roots: roots.to_vec() }
    }
}

/// 統計を計算し直す必要があるか。前回がない、新しく読んだバイトがある、入力が変わったときに true
pub fn needs_recompute(prev: Option<&StatsInputs>, current: &StatsInputs, bytes_read: u64) -> bool {
    bytes_read > 0 || prev != Some(current)
}

pub fn compute_stats(
    records: &[&UsageRecord],
    now: DateTime<Utc>,
    tz: FixedOffset,
    prices: &PriceTable,
    roots: &[String],
) -> Stats {
    let it = || records.iter().copied();
    let days: Vec<i64> = PeriodKey::ALL.iter().map(|p| p.days()).collect();
    let sessions = session_candidates(records, now, tz, prices, &days, CANDIDATES_PER_KEY);
    Stats {
        periods: PeriodKey::ALL
            .into_iter()
            .zip(sessions)
            .map(|(p, sessions)| (p, PeriodStats { range: range_stats(it(), now, tz, prices, roots, p.days()), sessions }))
            .collect(),
        heatmaps: HEATMAP_PERIODS.into_iter().map(|p| (p, heatmap(it(), now, tz, p.days()))).collect(),
        log_start: oldest_log_day(records, tz),
        months: compute_months(it(), tz),
        days: compute_days(it(), tz),
    }
}

/// 会話の一覧に題名を入れた Stats を返す。題名はログの custom-title と ai-title から読む
pub fn with_titles(stats: Stats, titles: &HashMap<String, String>) -> Stats {
    let periods = stats
        .periods
        .into_iter()
        .map(|(k, p)| {
            let sessions = p
                .sessions
                .into_iter()
                .map(|s| SessionRow { title: titles.get(&s.session_id).cloned(), ..s })
                .collect();
            (k, PeriodStats { sessions, ..p })
        })
        .collect();
    Stats { periods, ..stats }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::default_price_table;
    use crate::project::default_project_roots;
    use crate::test_support::record;
    use chrono::{Duration, TimeZone};

    fn jst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    // 2026-09-27 12:00 JST
    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, 3, 0, 0).unwrap()
    }

    #[test]
    fn recompute_only_when_logs_or_inputs_change() {
        let prices = default_price_table();
        let roots = default_project_roots();
        let base = StatsInputs::new(now(), jst(), &prices, &roots);
        // 初回は必ず計算する
        assert!(needs_recompute(None, &base, 0));
        // 何も変わらなければ省く
        assert!(!needs_recompute(Some(&base), &StatsInputs::new(now() + Duration::hours(1), jst(), &prices, &roots), 0));
        // 新しく読んだログがあれば計算する
        assert!(needs_recompute(Some(&base), &base, 1));
        // 日付が変われば計算する
        assert!(needs_recompute(Some(&base), &StatsInputs::new(now() + Duration::days(1), jst(), &prices, &roots), 0));
        // 単価表やプロジェクトの根が変われば計算する
        let mut p2 = prices.clone();
        p2.values_mut().next().unwrap().input += 1.0;
        assert!(needs_recompute(Some(&base), &StatsInputs::new(now(), jst(), &p2, &roots), 0));
        assert!(needs_recompute(Some(&base), &StatsInputs::new(now(), jst(), &prices, &["x".to_string()]), 0));
    }

    #[test]
    fn computes_every_period_and_log_start() {
        let recs = [
            UsageRecord { output: 1, session_id: Some("new".into()), ..record("a", "claude-sonnet-5", now()) },
            UsageRecord { output: 2, session_id: Some("old".into()), ..record("b", "claude-sonnet-5", now() - Duration::days(20)) },
        ];
        let refs: Vec<&UsageRecord> = recs.iter().collect();
        let s = compute_stats(&refs, now(), jst(), &default_price_table(), &default_project_roots());
        assert_eq!(s.periods.len(), 4);
        assert_eq!(s.periods[&PeriodKey::D365].range.mix.total_tokens, 3);
        assert_eq!(s.periods[&PeriodKey::D7].range.mix.total_tokens, 1);
        assert_eq!(s.periods[&PeriodKey::D30].range.mix.total_tokens, 3);
        assert_eq!(s.periods[&PeriodKey::D90].range.mix.total_tokens, 3);
        assert_eq!(s.periods[&PeriodKey::D7].sessions.len(), 1);
        assert_eq!(s.periods[&PeriodKey::D30].sessions.len(), 2);
        assert_eq!(s.heatmaps.keys().copied().collect::<Vec<_>>(), [PeriodKey::D30, PeriodKey::D90, PeriodKey::D365]);
        assert_eq!(s.log_start.map(|d| d.to_string()).as_deref(), Some("2026-09-07"));
    }

    #[test]
    fn with_titles_fills_known_sessions_only() {
        let recs = [
            UsageRecord { session_id: Some("s1".into()), ..record("a", "claude-sonnet-5", now()) },
            UsageRecord { session_id: Some("s2".into()), ..record("b", "claude-sonnet-5", now()) },
        ];
        let refs: Vec<&UsageRecord> = recs.iter().collect();
        let s = compute_stats(&refs, now(), jst(), &default_price_table(), &default_project_roots());
        let titles = HashMap::from([("s1".to_string(), "題名".to_string())]);
        let s = with_titles(s, &titles);
        let rows = &s.periods[&PeriodKey::D7].sessions;
        let title_of = |id: &str| rows.iter().find(|r| r.session_id == id).and_then(|r| r.title.clone());
        assert_eq!(title_of("s1").as_deref(), Some("題名"));
        assert_eq!(title_of("s2"), None);
    }
}
