use crate::period::within_days;
use crate::record::UsageRecord;
use chrono::{DateTime, Datelike, FixedOffset, Timelike, Utc};

/// [曜日（0が日曜）][時（0〜23）] ごとのトークン量
pub type Heatmap = [[u64; 24]; 7];

/// 今日を含む days 暦日の、曜日×時ごとのトークン量。曜日と時は実行時の時差で決める
pub fn heatmap<'a>(
    records: impl IntoIterator<Item = &'a UsageRecord>,
    now: DateTime<Utc>,
    tz: FixedOffset,
    days: i64,
) -> Heatmap {
    let mut grid: Heatmap = [[0; 24]; 7];
    for r in records.into_iter().filter(|r| within_days(r.timestamp, now, tz, days)) {
        let local = r.timestamp.with_timezone(&tz);
        grid[local.weekday().num_days_from_sunday() as usize][local.hour() as usize] += r.total_tokens();
    }
    grid
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::record;
    use chrono::TimeZone;

    fn jst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    #[test]
    fn sunday_23h_and_monday_0h_are_separate_cells() {
        // 2026-09-27 は日曜。JST 23:30 = UTC 14:30、翌月曜 JST 0:30 = UTC 15:30
        let sun = Utc.with_ymd_and_hms(2026, 9, 27, 14, 30, 0).unwrap();
        let mon = Utc.with_ymd_and_hms(2026, 9, 27, 15, 30, 0).unwrap();
        let recs = vec![
            UsageRecord { output: 5, ..record("a", "claude-opus-5", sun) },
            UsageRecord { output: 7, ..record("b", "claude-opus-5", mon) },
        ];
        let g = heatmap(&recs, mon, jst(), 30);
        assert_eq!(g[0][23], 5);
        assert_eq!(g[1][0], 7);
        assert_eq!(g.iter().flatten().sum::<u64>(), 12);
    }

    #[test]
    fn ignores_records_outside_the_period() {
        let now = Utc.with_ymd_and_hms(2026, 9, 27, 3, 0, 0).unwrap();
        // 今日を含む30暦日の初日は 8/29。8/28 23:59 JST は外
        let before_30 = Utc.with_ymd_and_hms(2026, 8, 28, 14, 59, 0).unwrap();
        let first_30 = Utc.with_ymd_and_hms(2026, 8, 28, 15, 0, 0).unwrap();
        // 今日を含む90暦日の初日は 6/30。6/29 23:59 JST は外
        let before_90 = Utc.with_ymd_and_hms(2026, 6, 29, 14, 59, 0).unwrap();
        let first_90 = Utc.with_ymd_and_hms(2026, 6, 29, 15, 0, 0).unwrap();
        let recs = vec![
            UsageRecord { output: 5, ..record("a", "claude-opus-5", before_30) },
            UsageRecord { output: 7, ..record("b", "claude-opus-5", first_30) },
            UsageRecord { output: 11, ..record("c", "claude-opus-5", before_90) },
            UsageRecord { output: 13, ..record("d", "claude-opus-5", first_90) },
        ];
        assert_eq!(heatmap(&recs, now, jst(), 30).iter().flatten().sum::<u64>(), 7);
        assert_eq!(heatmap(&recs, now, jst(), 90).iter().flatten().sum::<u64>(), 5 + 7 + 13);
    }
}
