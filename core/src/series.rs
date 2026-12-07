//! トークングラフの棒（7日は1日1本、30日と90日は日曜始まりの週で1本、365日は暦月で1本）と、ログの最古の日

use crate::book::Book;
use crate::daily::day_key;
use crate::period::local_date;
use crate::record::UsageRecord;
use crate::view_prefs::PeriodKey;
use chrono::{Datelike, Duration, FixedOffset, NaiveDate};
use serde::Serialize;

/// トークングラフの1本。start から end まで（両端を含む）の合計
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenBar {
    pub start: NaiveDate,
    pub end: NaiveDate,
    pub tokens: u64,
}

/// 今日を含む期間の棒。値は日ごとの集計（daily.json とログの計算値を突き合わせた後の値）から取るので、
/// ログより古い日も出せる。7日は1日1本。30日と90日は日曜で区切り、期間の初日が週の途中なら最初の棒はその日から。
/// 365日は暦月の1日で区切り、最初の棒は期間の初日から（月の途中なら、その月の残りの日だけ）
pub fn token_series(days: &Book, today: NaiveDate, period: PeriodKey) -> Vec<TokenBar> {
    let first = today - Duration::days(period.days() - 1);
    let mut bars: Vec<TokenBar> = Vec::new();
    let mut d = first;
    while d <= today {
        let tokens = days.get(&day_key(d)).map_or(0, |e| e.total_tokens());
        let boundary = match period {
            PeriodKey::D7 => true,
            PeriodKey::D30 | PeriodKey::D90 => d.weekday().num_days_from_sunday() == 0,
            PeriodKey::D365 => d.day() == 1,
        };
        let starts_bar = boundary || bars.is_empty();
        if starts_bar {
            bars.push(TokenBar { start: d, end: d, tokens });
        } else if let Some(bar) = bars.last_mut() {
            bar.end = d;
            bar.tokens += tokens;
        }
        d = d + Duration::days(1);
    }
    bars
}

/// ログに残る最も古い応答の暦日（実行時の時差）。応答がなければ None
pub fn oldest_log_day(records: &[&UsageRecord], tz: FixedOffset) -> Option<NaiveDate> {
    records.iter().map(|r| local_date(r.timestamp, tz)).min()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::{PeriodEntry, TokenCounts};
    use crate::test_support::record;
    use chrono::{DateTime, TimeZone, Utc};
    use std::collections::BTreeMap;

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn entry(output: u64) -> PeriodEntry {
        PeriodEntry {
            coverage_start: Utc.with_ymd_and_hms(2026, 1, 1, 0, 0, 0).unwrap(),
            models: BTreeMap::from([("claude-sonnet-5".to_string(), TokenCounts { output, ..Default::default() })]),
        }
    }

    /// 2026-09-28 は月曜、2026-09-27 は日曜
    fn book() -> Book {
        Book::from([
            // 8/30（日）はログの保持期間より古いが daily.json には残っている日
            ("2026-08-30".to_string(), entry(100)),
            ("2026-09-05".to_string(), entry(1)),
            ("2026-09-06".to_string(), entry(2)),
            ("2026-09-22".to_string(), entry(3)),
            ("2026-09-27".to_string(), entry(4)),
            ("2026-09-28".to_string(), entry(5)),
        ])
    }

    #[test]
    fn seven_days_are_one_bar_per_day() {
        let bars = token_series(&book(), date("2026-09-28"), PeriodKey::D7);
        assert_eq!(bars.len(), 7);
        assert_eq!((bars[0].start, bars[0].end), (date("2026-09-22"), date("2026-09-22")));
        let tokens: Vec<u64> = bars.iter().map(|b| b.tokens).collect();
        assert_eq!(tokens, [3, 0, 0, 0, 0, 4, 5]);
    }

    #[test]
    fn thirty_days_are_weeks_from_sunday_including_daily_json_only_days() {
        let bars = token_series(&book(), date("2026-09-28"), PeriodKey::D30);
        // 初日は 8/30（日）。8/30〜9/5、9/6〜9/12、9/13〜9/19、9/20〜9/26、9/27〜9/28
        let spans: Vec<(String, String)> = bars.iter().map(|b| (b.start.to_string(), b.end.to_string())).collect();
        assert_eq!(spans[0], ("2026-08-30".to_string(), "2026-09-05".to_string()));
        assert_eq!(spans[4], ("2026-09-27".to_string(), "2026-09-28".to_string()));
        assert_eq!(bars.len(), 5);
        assert_eq!(bars[0].tokens, 101);
        assert_eq!(bars[1].tokens, 2);
        assert_eq!(bars[3].tokens, 3);
        assert_eq!(bars[4].tokens, 9);
    }

    #[test]
    fn ninety_days_start_mid_week_then_follow_sundays() {
        let bars = token_series(&book(), date("2026-09-28"), PeriodKey::D90);
        // 初日の 7/1 は水曜。最初の棒は 7/1〜7/4、次から 7/5（日）ごと
        assert_eq!((bars[0].start, bars[0].end), (date("2026-07-01"), date("2026-07-04")));
        assert_eq!(bars[1].start, date("2026-07-05"));
        assert_eq!(bars.len(), 14);
        assert_eq!(bars.iter().map(|b| b.tokens).sum::<u64>(), 115);
    }

    #[test]
    fn a_year_is_one_bar_per_calendar_month() {
        let bars = token_series(&book(), date("2026-09-28"), PeriodKey::D365);
        // 初日は 2025-09-29。2025年9月の残り2日、10月から8月までの11か月、今月の9/1〜9/28
        assert_eq!(bars.len(), 13);
        assert_eq!((bars[0].start, bars[0].end), (date("2025-09-29"), date("2025-09-30")));
        assert_eq!((bars[1].start, bars[1].end), (date("2025-10-01"), date("2025-10-31")));
        assert_eq!((bars[12].start, bars[12].end), (date("2026-09-01"), date("2026-09-28")));
        assert_eq!(bars[11].tokens, 100);
        assert_eq!(bars[12].tokens, 15);
    }

    #[test]
    fn oldest_log_day_is_the_earliest_local_date() {
        let tz = chrono::FixedOffset::east_opt(9 * 3600).unwrap();
        let at = |h: u32, d: u32| -> DateTime<Utc> { Utc.with_ymd_and_hms(2026, 9, d, h, 0, 0).unwrap() };
        // UTC 8/14 15:00 は JST 8/15 0:00
        let recs = [record("a", "m", at(3, 20)), record("b", "m", Utc.with_ymd_and_hms(2026, 8, 14, 15, 0, 0).unwrap())];
        let refs: Vec<&UsageRecord> = recs.iter().collect();
        assert_eq!(oldest_log_day(&refs, tz), Some(date("2026-08-15")));
    }

    #[test]
    fn oldest_log_day_is_none_without_records() {
        let tz = chrono::FixedOffset::east_opt(9 * 3600).unwrap();
        assert_eq!(oldest_log_day(&[], tz), None);
    }
}
