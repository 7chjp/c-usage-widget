use crate::book::{compute_book, entry_cost, load_book, Book, BookLoad};
use crate::pricing::PriceTable;
use crate::record::UsageRecord;
use chrono::{Duration, FixedOffset, NaiveDate};
use std::path::Path;

/// 今日に加えて保存する過去の日数（今日と過去365日の計366日）
pub const KEEP_PAST_DAYS: i64 = 365;
/// 稼働マスに渡す日数。最大の53週を、今日を含む週まで並べても収まる長さ
pub const CALENDAR_DAYS: i64 = 53 * 7;

pub fn day_key(date: NaiveDate) -> String {
    date.format("%Y-%m-%d").to_string()
}

fn parse_day(key: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(key, "%Y-%m-%d").ok()
}

/// ログから日×モデルごとのトークン量とカバー開始を計算する。日は実行時の時差での暦日
pub fn compute_days<'a>(records: impl IntoIterator<Item = &'a UsageRecord>, tz: FixedOffset) -> Book {
    compute_book(records, tz, day_key)
}

/// 今日から KEEP_PAST_DAYS 日前より古い日と、日付として読めないキーを除く。今日より先の日は残す
pub fn prune_days(book: &Book, today: NaiveDate) -> Book {
    let oldest = today - Duration::days(KEEP_PAST_DAYS);
    book.iter()
        .filter(|(k, _)| parse_day(k).is_some_and(|d| d >= oldest))
        .map(|(k, e)| (k.clone(), e.clone()))
        .collect()
}

/// 稼働マスの1日分
#[derive(Debug, Clone, PartialEq)]
pub struct CalendarRow {
    pub date: NaiveDate,
    pub tokens: u64,
    pub cost_usd: f64,
    pub has_unpriced: bool,
}

/// 今日を含む CALENDAR_DAYS 日のうち、利用があった日を古い順に。金額は現在の単価表で計算する
pub fn calendar_rows(book: &Book, today: NaiveDate, prices: &PriceTable) -> Vec<CalendarRow> {
    let first = today - Duration::days(CALENDAR_DAYS - 1);
    book.iter()
        .filter_map(|(k, e)| {
            let date = parse_day(k)?;
            let tokens = e.total_tokens();
            if date < first || date > today || tokens == 0 {
                return None;
            }
            let (cost_usd, has_unpriced) = entry_cost(e, prices);
            Some(CalendarRow { date, tokens, cost_usd, has_unpriced })
        })
        .collect()
}

pub fn load_daily(path: &Path) -> BookLoad {
    load_book(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::book::{reconcile, PeriodEntry, TokenCounts};
    use crate::pricing::default_price_table;
    use crate::record::UsageRecord;
    use crate::test_support::record;
    use chrono::{DateTime, FixedOffset, NaiveDate, TimeZone, Utc};
    use std::collections::BTreeMap;
    use std::fs;

    fn jst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    fn at(m: u32, d: u32, h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, m, d, h, 0, 0).unwrap()
    }

    fn date(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn entry(start: DateTime<Utc>, output: u64) -> PeriodEntry {
        PeriodEntry {
            coverage_start: start,
            models: BTreeMap::from([("claude-sonnet-5".to_string(), TokenCounts { output, ..Default::default() })]),
        }
    }

    #[test]
    fn jst_23h_and_0h_are_different_days() {
        // UTC 9/27 14:30 は JST 9/27 23:30、UTC 9/27 15:30 は JST 9/28 0:30
        let recs = vec![
            UsageRecord { output: 5, ..record("a", "claude-opus-5", Utc.with_ymd_and_hms(2026, 9, 27, 14, 30, 0).unwrap()) },
            UsageRecord { output: 7, ..record("b", "claude-opus-5", Utc.with_ymd_and_hms(2026, 9, 27, 15, 30, 0).unwrap()) },
        ];
        let book = compute_days(&recs, jst());
        assert_eq!(book.keys().collect::<Vec<_>>(), ["2026-09-27", "2026-09-28"]);
        assert_eq!(book["2026-09-27"].models["claude-opus-5"].output, 5);
        assert_eq!(book["2026-09-28"].models["claude-opus-5"].output, 7);
    }

    #[test]
    fn day_reconcile_follows_monthly_rules() {
        let saved = Book::from([
            ("2026-09-20".to_string(), entry(at(9, 20, 1), 100)),
            ("2026-09-21".to_string(), entry(at(9, 21, 1), 10)),
        ]);
        let computed = Book::from([
            // ログの先頭が消えてカバー開始が遅くなった日: 保存値を残す
            ("2026-09-20".to_string(), entry(at(9, 20, 5), 3)),
            // カバー開始が同じで値が増えた日: 増えた値を採る
            ("2026-09-21".to_string(), entry(at(9, 21, 1), 20)),
        ]);
        let out = reconcile(&saved, &computed);
        assert_eq!(out["2026-09-20"], saved["2026-09-20"]);
        assert_eq!(out["2026-09-21"], computed["2026-09-21"]);
    }

    #[test]
    fn never_shrinks_saved_days() {
        // 計算値のカバー開始が早くても同じでも、保存済みの日は減らさない
        let saved = Book::from([
            ("2026-09-20".to_string(), entry(at(9, 20, 1), 100)),
            ("2026-09-21".to_string(), entry(at(9, 21, 1), 1000)),
        ]);
        let computed = Book::from([
            ("2026-09-20".to_string(), entry(at(9, 20, 0), 3)),
            ("2026-09-21".to_string(), entry(at(9, 21, 1), 10)),
            ("2026-09-28".to_string(), entry(at(9, 28, 0), 1)),
        ]);
        let out = prune_days(&reconcile(&saved, &computed), date("2026-09-28"));
        assert_eq!(out["2026-09-20"].models["claude-sonnet-5"].output, 100);
        assert_eq!(out["2026-09-20"].coverage_start, at(9, 20, 0));
        assert_eq!(out["2026-09-21"], saved["2026-09-21"]);
        assert_eq!(out["2026-09-28"], computed["2026-09-28"]);
    }

    #[test]
    fn keeps_365_days_back_and_drops_366() {
        let e = entry(at(9, 1, 0), 1);
        let book = Book::from([
            ("2025-09-27".to_string(), e.clone()),
            ("2025-09-28".to_string(), e.clone()),
            ("2026-09-28".to_string(), e.clone()),
            ("garbage".to_string(), e.clone()),
        ]);
        // 2026-09-28 の365日前は 2025-09-28、366日前は 2025-09-27
        let out = prune_days(&book, date("2026-09-28"));
        assert_eq!(out.keys().collect::<Vec<_>>(), ["2025-09-28", "2026-09-28"]);
    }

    #[test]
    fn calendar_rows_skip_empty_and_old_days_and_price_each_day() {
        let zero = PeriodEntry {
            coverage_start: at(9, 27, 0),
            models: BTreeMap::from([("claude-sonnet-5".to_string(), TokenCounts::default())]),
        };
        // 今日（2026-09-28）を含む371日の初日は 2025-09-23
        let book = Book::from([
            ("2025-09-22".to_string(), entry(at(9, 1, 0), 5)),
            ("2025-09-23".to_string(), entry(at(9, 1, 0), 5)),
            ("2026-09-27".to_string(), zero),
            ("2026-09-28".to_string(), entry(at(9, 28, 0), 1_000_000)),
        ]);
        let rows = calendar_rows(&book, date("2026-09-28"), &default_price_table());
        let dates: Vec<String> = rows.iter().map(|r| r.date.to_string()).collect();
        assert_eq!(dates, ["2025-09-23", "2026-09-28"]);
        assert_eq!(rows[1].tokens, 1_000_000);
        assert!((rows[1].cost_usd - 10.0).abs() < 1e-9);
        assert!(!rows[1].has_unpriced);
    }

    #[test]
    fn broken_daily_is_reported_and_left_as_is() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("daily.json");
        assert_eq!(load_daily(&p), BookLoad::Missing);
        fs::write(&p, "{ broken").unwrap();
        assert_eq!(load_daily(&p), BookLoad::Invalid);
        assert_eq!(fs::read_to_string(&p).unwrap(), "{ broken");
    }

    #[test]
    fn daily_with_bom_loads_and_non_utf8_is_invalid() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("daily.json");
        fs::write(&p, b"\xEF\xBB\xBF{}").unwrap();
        assert_eq!(load_daily(&p), BookLoad::Loaded(Book::new()));
        let bytes: &[u8] = b"{\"\x8a\x4a\":1}";
        fs::write(&p, bytes).unwrap();
        assert_eq!(load_daily(&p), BookLoad::Invalid);
        assert_eq!(fs::read(&p).unwrap(), bytes);
    }

    #[test]
    fn file_uses_day_keys_and_spec_shape() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("daily.json");
        let book = Book::from([("2026-09-28".to_string(), entry(at(9, 27, 15), 2))]);
        crate::config::save_json(&p, &book).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"2026-09-28\""));
        assert!(text.contains("\"coverageStart\""));
        assert!(text.contains("\"cacheWrite5m\""));
        assert_eq!(load_daily(&p), BookLoad::Loaded(book));
    }
}
