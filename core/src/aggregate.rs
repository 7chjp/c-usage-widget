use crate::pricing::{cost_usd, PriceTable};
use crate::record::UsageRecord;
use chrono::{DateTime, Duration, FixedOffset, NaiveDate, Utc};
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DailyTokens {
    pub date: NaiveDate,
    pub tokens: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelTurns {
    pub model: String,
    pub turns: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Aggregate {
    /// 古い日から今日までの7日分
    pub daily: Vec<DailyTokens>,
    pub week_total: u64,
    /// ログに残っている全期間の合計
    pub retained_total: u64,
    /// 直近7日。ターン数の多い順、同数は名前順
    pub model_turns: Vec<ModelTurns>,
    pub week_cost_usd: f64,
    pub has_unpriced: bool,
}

pub fn aggregate<'a>(
    records: impl IntoIterator<Item = &'a UsageRecord>,
    now: DateTime<Utc>,
    tz: FixedOffset,
    prices: &PriceTable,
) -> Aggregate {
    let today = now.with_timezone(&tz).date_naive();
    let first = today - Duration::days(6);
    let mut daily: Vec<DailyTokens> = (0..7)
        .map(|i| DailyTokens { date: first + Duration::days(i), tokens: 0 })
        .collect();
    let mut turns: BTreeMap<String, u64> = BTreeMap::new();
    let mut retained_total = 0;
    let mut week_cost_usd = 0.0;
    let mut has_unpriced = false;

    for r in records {
        let tokens = r.total_tokens();
        retained_total += tokens;
        let day = r.timestamp.with_timezone(&tz).date_naive();
        if day < first || day > today {
            continue;
        }
        daily[(day - first).num_days() as usize].tokens += tokens;
        *turns.entry(r.model.clone()).or_default() += 1;
        match cost_usd(r, prices) {
            Some(c) => week_cost_usd += c,
            None => has_unpriced = true,
        }
    }

    let week_total = daily.iter().map(|d| d.tokens).sum();
    let mut model_turns: Vec<ModelTurns> = turns
        .into_iter()
        .map(|(model, turns)| ModelTurns { model, turns })
        .collect();
    model_turns.sort_by(|a, b| b.turns.cmp(&a.turns).then_with(|| a.model.cmp(&b.model)));

    Aggregate { daily, week_total, retained_total, model_turns, week_cost_usd, has_unpriced }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::default_price_table;
    use crate::record::UsageRecord;
    use chrono::{TimeZone, Utc};

    fn jst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    fn rec(id: &str, model: &str, ts: DateTime<Utc>, output: u64) -> UsageRecord {
        UsageRecord { output, ..crate::test_support::record(id, model, ts) }
    }

    // 2026-09-27 12:00 JST
    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, 3, 0, 0).unwrap()
    }

    #[test]
    fn splits_days_at_jst_midnight() {
        let recs = vec![
            rec("a", "claude-opus-5", Utc.with_ymd_and_hms(2026, 9, 26, 14, 59, 59).unwrap(), 10),
            rec("b", "claude-opus-5", Utc.with_ymd_and_hms(2026, 9, 26, 15, 0, 0).unwrap(), 20),
        ];
        let a = aggregate(&recs, now(), jst(), &default_price_table());
        assert_eq!(a.daily.len(), 7);
        assert_eq!(a.daily[6].date.to_string(), "2026-09-27");
        assert_eq!(a.daily[5].tokens, 10);
        assert_eq!(a.daily[6].tokens, 20);
        assert_eq!(a.week_total, 30);
    }

    #[test]
    fn old_records_count_only_toward_retained_total() {
        let recs = vec![
            rec("old", "claude-opus-5", Utc.with_ymd_and_hms(2026, 9, 19, 0, 0, 0).unwrap(), 100),
            rec("new", "claude-opus-5", now(), 1),
        ];
        let a = aggregate(&recs, now(), jst(), &default_price_table());
        assert_eq!(a.week_total, 1);
        assert_eq!(a.retained_total, 101);
        assert_eq!(a.model_turns, vec![ModelTurns { model: "claude-opus-5".into(), turns: 1 }]);
    }

    #[test]
    fn orders_models_by_turns_then_name() {
        let t = now();
        let recs = vec![
            rec("1", "claude-sonnet-5", t, 1),
            rec("2", "claude-sonnet-5", t, 1),
            rec("3", "claude-opus-5", t, 1),
            rec("4", "claude-haiku-4-5-20251001", t, 1),
        ];
        let a = aggregate(&recs, now(), jst(), &default_price_table());
        let names: Vec<_> = a.model_turns.iter().map(|m| m.model.as_str()).collect();
        assert_eq!(names, ["claude-sonnet-5", "claude-haiku-4-5-20251001", "claude-opus-5"]);
    }

    #[test]
    fn flags_unpriced_models_and_sums_priced_cost() {
        let recs = vec![
            rec("1", "claude-sonnet-5", now(), 1_000_000),
            rec("2", "claude-opus-9", now(), 1_000_000),
        ];
        let a = aggregate(&recs, now(), jst(), &default_price_table());
        assert!(a.has_unpriced);
        assert!((a.week_cost_usd - 10.0).abs() < 1e-9);
    }

    #[test]
    fn empty_input_gives_seven_zero_days() {
        let a = aggregate(std::iter::empty(), now(), jst(), &default_price_table());
        assert_eq!(a.daily.len(), 7);
        assert!(a.daily.iter().all(|d| d.tokens == 0));
        assert_eq!(a.daily[0].date.to_string(), "2026-09-21");
        assert!(!a.has_unpriced);
    }
}
