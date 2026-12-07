use chrono::{DateTime, Duration, FixedOffset, NaiveDate, Utc};

/// 実行時の時差での暦日
pub fn local_date(ts: DateTime<Utc>, tz: FixedOffset) -> NaiveDate {
    ts.with_timezone(&tz).date_naive()
}

/// 今日を含む days 暦日の、最初の日と今日
pub fn last_days(now: DateTime<Utc>, tz: FixedOffset, days: i64) -> (NaiveDate, NaiveDate) {
    let today = local_date(now, tz);
    (today - Duration::days(days - 1), today)
}

/// ts の暦日が last_days の範囲に入るか
pub fn within_days(ts: DateTime<Utc>, now: DateTime<Utc>, tz: FixedOffset, days: i64) -> bool {
    let (first, today) = last_days(now, tz, days);
    let d = local_date(ts, tz);
    first <= d && d <= today
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn jst() -> chrono::FixedOffset {
        chrono::FixedOffset::east_opt(9 * 3600).unwrap()
    }

    #[test]
    fn seven_days_include_today() {
        // 2026-09-27 12:00 JST
        let now = chrono::Utc.with_ymd_and_hms(2026, 9, 27, 3, 0, 0).unwrap();
        let (first, today) = last_days(now, jst(), 7);
        assert_eq!((first.to_string(), today.to_string()), ("2026-09-21".into(), "2026-09-27".into()));
        // 9/20 23:59 JST は外、9/21 0:00 JST は内
        assert!(!within_days(chrono::Utc.with_ymd_and_hms(2026, 9, 20, 14, 59, 59).unwrap(), now, jst(), 7));
        assert!(within_days(chrono::Utc.with_ymd_and_hms(2026, 9, 20, 15, 0, 0).unwrap(), now, jst(), 7));
    }
}
