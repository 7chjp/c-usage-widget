use crate::book::{compute_book, entry_cost, load_book, Book, BookLoad, PeriodEntry};
use crate::pricing::PriceTable;
use crate::record::UsageRecord;
use chrono::{DateTime, Datelike, FixedOffset, NaiveDate, Utc};
use std::path::Path;

pub use crate::book::{reconcile, TokenCounts};

/// 第2版からの名前。中身は book の PeriodEntry で、daily.json と共通
pub type MonthEntry = PeriodEntry;
/// キーは "2026-09" の形の暦月（実行時の時差で決める）
pub type MonthlyBook = Book;
pub type MonthlyLoad = BookLoad;

pub fn month_key(date: NaiveDate) -> String {
    format!("{:04}-{:02}", date.year(), date.month())
}

/// ログから月×モデルごとのトークン量とカバー開始を計算する
pub fn compute_months<'a>(records: impl IntoIterator<Item = &'a UsageRecord>, tz: FixedOffset) -> MonthlyBook {
    compute_book(records, tz, month_key)
}

/// 現在の単価表で換算する。単価表にないモデルを含めば has_unpriced が真
pub fn month_cost(entry: &MonthEntry, prices: &PriceTable) -> (f64, bool) {
    entry_cost(entry, prices)
}

#[derive(Debug, Clone, PartialEq)]
pub struct MonthRow {
    /// "2026-09"
    pub month: String,
    /// カバー開始の暦日。月初より後なら partial が真
    pub from: NaiveDate,
    pub partial: bool,
    pub cost_usd: f64,
    pub has_unpriced: bool,
}

fn row(key: &str, entry: &MonthEntry, tz: FixedOffset, prices: &PriceTable) -> MonthRow {
    let from = entry.coverage_start.with_timezone(&tz).date_naive();
    let (cost_usd, has_unpriced) = month_cost(entry, prices);
    MonthRow { month: key.to_string(), from, partial: from.day() > 1, cost_usd, has_unpriced }
}

/// 今月の行。記録がなければ0円、月初から
pub fn current_month(book: &MonthlyBook, now: DateTime<Utc>, tz: FixedOffset, prices: &PriceTable) -> MonthRow {
    let today = now.with_timezone(&tz).date_naive();
    let key = month_key(today);
    match book.get(&key) {
        Some(e) => row(&key, e, tz, prices),
        None => MonthRow {
            month: key,
            from: today.with_day(1).unwrap_or(today),
            partial: false,
            cost_usd: 0.0,
            has_unpriced: false,
        },
    }
}

/// 今月を含む直近 months か月のうち記録のある月を、新しい順に
pub fn recent_months(
    book: &MonthlyBook,
    now: DateTime<Utc>,
    tz: FixedOffset,
    prices: &PriceTable,
    months: usize,
) -> Vec<MonthRow> {
    let current = month_key(now.with_timezone(&tz).date_naive());
    book.iter()
        .rev()
        .filter(|(k, _)| k.as_str() <= current.as_str())
        .take_while(|(k, _)| months_between(k, &current).is_some_and(|d| d < months as i32))
        .map(|(k, e)| row(k, e, tz, prices))
        .collect()
}

/// 今月を先頭に、今月より前のすべての月を新しい順に。今月の記録がなければ今月は0円の行にする。
/// 節約額の総計に使うので、画面の棒の数（12か月）で切らない
pub fn all_months(book: &MonthlyBook, now: DateTime<Utc>, tz: FixedOffset, prices: &PriceTable) -> Vec<MonthRow> {
    let current = current_month(book, now, tz, prices);
    let older: Vec<MonthRow> = book
        .iter()
        .rev()
        .filter(|(k, _)| k.as_str() < current.month.as_str())
        .map(|(k, e)| row(k, e, tz, prices))
        .collect();
    std::iter::once(current).chain(older).collect()
}

fn months_between(older: &str, newer: &str) -> Option<i32> {
    let parse = |k: &str| -> Option<i32> {
        let (y, m) = k.split_once('-')?;
        Some(y.parse::<i32>().ok()? * 12 + m.parse::<i32>().ok()? - 1)
    };
    Some(parse(newer)? - parse(older)?)
}

pub fn load_monthly(path: &Path) -> MonthlyLoad {
    load_book(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::{default_price_table, ModelPrice};
    use crate::test_support::record;
    use chrono::TimeZone;
    use std::collections::BTreeMap;
    use std::fs;

    fn jst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    fn at(m: u32, d: u32, h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, m, d, h, 0, 0).unwrap()
    }

    fn entry(start: DateTime<Utc>, output: u64) -> MonthEntry {
        MonthEntry {
            coverage_start: start,
            models: BTreeMap::from([("claude-sonnet-5".to_string(), TokenCounts { output, ..Default::default() })]),
        }
    }

    #[test]
    fn splits_months_at_local_midnight() {
        // UTC 9/30 14:59 は JST 9/30 23:59、UTC 9/30 15:00 は JST 10/1 0:00
        let recs = vec![
            UsageRecord { output: 5, ..record("a", "claude-sonnet-5", Utc.with_ymd_and_hms(2026, 9, 30, 14, 59, 0).unwrap()) },
            UsageRecord { output: 7, ..record("b", "claude-sonnet-5", Utc.with_ymd_and_hms(2026, 9, 30, 15, 0, 0).unwrap()) },
            UsageRecord { output: 1, ..record("c", "claude-sonnet-5", at(9, 15, 0)) },
        ];
        let book = compute_months(&recs, jst());
        assert_eq!(book.keys().collect::<Vec<_>>(), ["2026-09", "2026-10"]);
        assert_eq!(book["2026-09"].models["claude-sonnet-5"].output, 6);
        assert_eq!(book["2026-09"].coverage_start, at(9, 15, 0));
        assert_eq!(book["2026-10"].models["claude-sonnet-5"].output, 7);
    }

    #[test]
    fn later_coverage_keeps_saved_and_larger_counts_win() {
        let saved = MonthlyBook::from([
            ("2026-08".to_string(), entry(at(8, 1, 0), 100)),
            ("2026-09".to_string(), entry(at(9, 1, 0), 10)),
        ]);
        let computed = MonthlyBook::from([
            // 8月のログは途中から消えている: 保存値を残す
            ("2026-08".to_string(), entry(at(8, 20, 0), 3)),
            // 9月は同じカバー開始で値が増えた: 増えた値を採る
            ("2026-09".to_string(), entry(at(9, 1, 0), 20)),
            ("2026-10".to_string(), entry(at(10, 1, 0), 1)),
        ]);
        let out = reconcile(&saved, &computed);
        assert_eq!(out["2026-08"], saved["2026-08"]);
        assert_eq!(out["2026-09"], computed["2026-09"]);
        assert_eq!(out["2026-10"], computed["2026-10"]);
        // カバー開始が早い計算値でも、値は大きいほうを採り、カバー開始は早いほうにする
        let earlier = MonthlyBook::from([("2026-08".to_string(), entry(at(7, 31, 20), 50))]);
        assert_eq!(reconcile(&saved, &earlier)["2026-08"], entry(at(7, 31, 20), 100));
    }

    #[test]
    fn same_coverage_start_with_fewer_tokens_never_shrinks_saved_month() {
        // 月の最初の応答を含むファイルだけが残り、ほかのファイルが消えた場合。保存値を減らさない
        let saved = MonthlyBook::from([("2026-08".to_string(), entry(at(8, 1, 0), 1000))]);
        let computed = MonthlyBook::from([("2026-08".to_string(), entry(at(8, 1, 0), 10))]);
        assert_eq!(reconcile(&saved, &computed)["2026-08"], saved["2026-08"]);
    }

    #[test]
    fn smaller_computed_month_keeps_saved_counts() {
        let saved = MonthlyBook::from([("2026-09".to_string(), entry(at(9, 3, 0), 1000))]);
        let computed = MonthlyBook::from([
            ("2026-09".to_string(), entry(at(9, 1, 0), 2)),
            ("2026-10".to_string(), entry(at(10, 1, 0), 1)),
        ]);
        let out = reconcile(&saved, &computed);
        assert_eq!(out["2026-09"], entry(at(9, 1, 0), 1000));
        assert_eq!(out["2026-10"], computed["2026-10"]);
    }

    #[test]
    fn merges_field_by_field_with_max_and_earliest_coverage_start() {
        let saved = MonthlyBook::from([(
            "2026-09".to_string(),
            MonthEntry {
                coverage_start: at(9, 3, 0),
                models: BTreeMap::from([(
                    "claude-sonnet-5".to_string(),
                    TokenCounts { input: 5, output: 1000, cache_write_5m: 0, cache_write_1h: 0, cache_read: 0 },
                )]),
            },
        )]);
        let computed = MonthlyBook::from([(
            "2026-09".to_string(),
            MonthEntry {
                coverage_start: at(9, 1, 0),
                models: BTreeMap::from([(
                    "claude-sonnet-5".to_string(),
                    TokenCounts { input: 50, output: 2, cache_write_5m: 0, cache_write_1h: 0, cache_read: 0 },
                )]),
            },
        )]);
        let out = reconcile(&saved, &computed);
        let merged = &out["2026-09"];
        assert_eq!(merged.coverage_start, at(9, 1, 0));
        assert_eq!(merged.models["claude-sonnet-5"].input, 50);
        assert_eq!(merged.models["claude-sonnet-5"].output, 1000);
    }

    #[test]
    fn adds_a_model_seen_only_in_computed() {
        let saved = MonthlyBook::from([("2026-09".to_string(), entry(at(9, 3, 0), 1000))]);
        let computed = MonthlyBook::from([(
            "2026-09".to_string(),
            MonthEntry {
                coverage_start: at(9, 1, 0),
                models: BTreeMap::from([(
                    "claude-opus-5".to_string(),
                    TokenCounts { input: 0, output: 7, cache_write_5m: 0, cache_write_1h: 0, cache_read: 0 },
                )]),
            },
        )]);
        let out = reconcile(&saved, &computed);
        let merged = &out["2026-09"];
        assert_eq!(merged.models["claude-sonnet-5"].output, 1000);
        assert_eq!(merged.models["claude-opus-5"].output, 7);
    }

    #[test]
    fn cost_follows_current_price_table() {
        let e = entry(at(8, 1, 0), 1_000_000);
        let mut prices = default_price_table();
        assert_eq!(month_cost(&e, &prices), (10.0, false));
        prices.insert("claude-sonnet-5".into(), ModelPrice::new(3.0, 15.0, 0.3));
        assert_eq!(month_cost(&e, &prices), (15.0, false));
        prices.remove("claude-sonnet-5");
        assert_eq!(month_cost(&e, &prices), (0.0, true));
    }

    #[test]
    fn recent_months_are_newest_first_within_six_and_mark_partial() {
        let book: MonthlyBook = [(3, 1), (4, 2), (5, 1), (6, 1), (7, 1), (8, 15), (9, 1)]
            .into_iter()
            .map(|(m, d)| (format!("2026-{m:02}"), entry(at(m, d, 3), 1_000_000)))
            .collect();
        let now = at(9, 27, 3);
        let rows = recent_months(&book, now, jst(), &default_price_table(), 6);
        let keys: Vec<_> = rows.iter().map(|r| r.month.as_str()).collect();
        assert_eq!(keys, ["2026-09", "2026-08", "2026-07", "2026-06", "2026-05", "2026-04"]);
        assert!(!rows[0].partial);
        assert!(rows[1].partial);
        assert_eq!(rows[1].from.to_string(), "2026-08-15");
        assert!((rows[0].cost_usd - 10.0).abs() < 1e-9);
    }

    #[test]
    fn current_month_without_records_is_zero_from_first_day() {
        let now = at(9, 27, 3);
        let r = current_month(&MonthlyBook::new(), now, jst(), &default_price_table());
        assert_eq!((r.month.as_str(), r.from.to_string(), r.partial), ("2026-09", "2026-09-01".to_string(), false));
        assert_eq!(r.cost_usd, 0.0);
    }

    #[test]
    fn file_round_trip_uses_spec_shape() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("monthly.json");
        let book = MonthlyBook::from([("2026-09".to_string(), entry(at(9, 1, 0), 2))]);
        crate::config::save_json(&p, &book).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"coverageStart\""));
        assert!(text.contains("\"cacheWrite5m\""));
        assert_eq!(load_monthly(&p), MonthlyLoad::Loaded(book));
    }

    #[test]
    fn missing_and_broken_files() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("monthly.json");
        assert_eq!(load_monthly(&p), MonthlyLoad::Missing);
        fs::write(&p, "{ broken").unwrap();
        assert_eq!(load_monthly(&p), MonthlyLoad::Invalid);
        assert_eq!(fs::read_to_string(&p).unwrap(), "{ broken");
    }

    #[test]
    fn all_months_start_with_current_and_keep_every_older_month() {
        let book: MonthlyBook = [(2024, 11, 1), (2026, 1, 1), (2026, 9, 1), (2026, 10, 1)]
            .into_iter()
            .map(|(y, m, d)| (format!("{y}-{m:02}"), entry(Utc.with_ymd_and_hms(y, m, d, 3, 0, 0).unwrap(), 1)))
            .collect();
        let rows = all_months(&book, at(9, 27, 3), jst(), &default_price_table());
        let keys: Vec<_> = rows.iter().map(|r| r.month.as_str()).collect();
        // 今月より先の月（10月）は入れない。12か月より古い月も入れる
        assert_eq!(keys, ["2026-09", "2026-01", "2024-11"]);
    }

    #[test]
    fn current_month_without_records_comes_first_as_zero() {
        let book = MonthlyBook::from([("2026-08".to_string(), entry(at(8, 15, 0), 1_000_000))]);
        let rows = all_months(&book, at(9, 27, 3), jst(), &default_price_table());
        assert_eq!(rows[0].month, "2026-09");
        assert_eq!(rows[0].cost_usd, 0.0);
        assert_eq!(rows[1].month, "2026-08");
        assert!(rows[1].partial);
    }
}
