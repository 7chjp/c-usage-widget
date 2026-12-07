//! 月ごとの節約額（API 換算額 − 月額、負なら0）と、今年の合計、総計

use crate::monthly::{all_months, MonthRow, MonthlyBook};
use crate::pricing::PriceTable;
use chrono::{DateTime, Datelike, FixedOffset, Utc};

#[derive(Debug, Clone, PartialEq)]
pub struct MonthSavings {
    pub row: MonthRow,
    /// max(0, API 換算額 − 月額)
    pub saved_usd: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SavingsHistory {
    /// 今月を先頭に、monthly.json にあるすべての月を新しい順に
    pub months: Vec<MonthSavings>,
    /// 今年（1月から今月まで）の節約額の合計
    pub year_total_usd: f64,
    /// すべての月の節約額の合計
    pub all_total_usd: f64,
}

/// 1か月の節約額。API 換算額が月額に届かなければ0
pub fn saved_usd(api_usd: f64, monthly_usd: f64) -> f64 {
    (api_usd - monthly_usd).max(0.0)
}

/// 月額が分からない（None か0以下）なら None。月額は現在のプランの月額を過去の月にも当てはめる
pub fn savings_history(
    book: &MonthlyBook,
    now: DateTime<Utc>,
    tz: FixedOffset,
    prices: &PriceTable,
    monthly_usd: Option<f64>,
) -> Option<SavingsHistory> {
    let monthly = monthly_usd.filter(|m| *m > 0.0)?;
    let year = format!("{:04}-", now.with_timezone(&tz).year());
    let months: Vec<MonthSavings> = all_months(book, now, tz, prices)
        .into_iter()
        .map(|row| MonthSavings { saved_usd: saved_usd(row.cost_usd, monthly), row })
        .collect();
    let year_total_usd = months.iter().filter(|m| m.row.month.starts_with(&year)).map(|m| m.saved_usd).sum();
    let all_total_usd = months.iter().map(|m| m.saved_usd).sum();
    Some(SavingsHistory { months, year_total_usd, all_total_usd })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monthly::{MonthEntry, TokenCounts};
    use crate::pricing::default_price_table;
    use chrono::TimeZone;
    use std::collections::BTreeMap;

    fn jst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, 3, 0, 0).unwrap()
    }

    /// Sonnet 5 の出力 usd ドル分（$10/100万トークン）
    fn month(y: i32, m: u32, usd: u64) -> (String, MonthEntry) {
        let e = MonthEntry {
            coverage_start: Utc.with_ymd_and_hms(y, m, 1, 0, 0, 0).unwrap(),
            models: BTreeMap::from([(
                "claude-sonnet-5".to_string(),
                TokenCounts { output: usd * 100_000, ..Default::default() },
            )]),
        };
        (format!("{y}-{m:02}"), e)
    }

    fn history(book: &MonthlyBook, monthly: Option<f64>) -> Option<SavingsHistory> {
        savings_history(book, now(), jst(), &default_price_table(), monthly)
    }

    #[test]
    fn months_below_the_fee_save_zero() {
        let book = MonthlyBook::from([month(2026, 8, 10), month(2026, 9, 100)]);
        let h = history(&book, Some(20.0)).unwrap();
        let saved: Vec<(String, f64)> = h.months.iter().map(|m| (m.row.month.clone(), m.saved_usd)).collect();
        assert_eq!(saved.len(), 2);
        assert_eq!(saved[0].0, "2026-09");
        assert!((saved[0].1 - 80.0).abs() < 1e-9);
        assert_eq!(saved[1], ("2026-08".to_string(), 0.0));
        assert_eq!(saved_usd(10.0, 20.0), 0.0);
    }

    #[test]
    fn year_total_adds_only_this_year_and_all_total_adds_every_month() {
        let book = MonthlyBook::from([
            month(2025, 11, 50),
            month(2025, 12, 30),
            month(2026, 1, 40),
            month(2026, 9, 100),
        ]);
        let h = history(&book, Some(20.0)).unwrap();
        // 今年: 1月 20 + 9月 80。総計: さらに 2025-11 の 30 と 2025-12 の 10
        assert!((h.year_total_usd - 100.0).abs() < 1e-9);
        assert!((h.all_total_usd - 140.0).abs() < 1e-9);
        assert_eq!(h.months.last().map(|m| m.row.month.as_str()), Some("2025-11"));
    }

    #[test]
    fn unknown_fee_gives_no_history() {
        let book = MonthlyBook::from([month(2026, 9, 100)]);
        assert_eq!(history(&book, None), None);
        assert_eq!(history(&book, Some(0.0)), None);
    }

    #[test]
    fn empty_book_still_has_this_month_at_zero() {
        let h = history(&MonthlyBook::new(), Some(20.0)).unwrap();
        assert_eq!(h.months.len(), 1);
        assert_eq!(h.months[0].row.month, "2026-09");
        assert_eq!((h.months[0].saved_usd, h.year_total_usd, h.all_total_usd), (0.0, 0.0, 0.0));
    }
}
