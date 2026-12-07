//! キャッシュの効き具合。ヒット率と、キャッシュで浮いた金額（読み出しで浮いた分から書き込みの割増を引いたもの）

use crate::pricing::PriceTable;
use crate::record::UsageRecord;

/// 期間のキャッシュの集計。金額は米ドル（円への換算は画面用の形にするときに行う）
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CacheStats {
    /// キャッシュ読み出し ÷ （入力 + 書き込み5分 + 書き込み1時間 + 読み出し）。分母が0なら0。単価のないモデルも数える
    pub hit_rate: f64,
    /// 読み出しを入力単価で払った場合との差。読み出し × （入力単価 − 読み出し単価）
    pub gross_saved_usd: f64,
    /// 書き込みが入力単価より高い分。5分 ×（5分書き込み単価 − 入力単価）+ 1時間 ×（1時間書き込み単価 − 入力単価）
    pub write_premium_usd: f64,
    /// 単価表にないモデルの応答があった（その応答は金額に入っていない）
    pub has_unpriced: bool,
}

impl CacheStats {
    /// キャッシュで浮いた金額。負なら書き込みの割増のほうが大きい
    pub fn net_saved_usd(&self) -> f64 {
        self.gross_saved_usd - self.write_premium_usd
    }
}

pub fn cache_stats<'a>(records: impl IntoIterator<Item = &'a UsageRecord>, prices: &PriceTable) -> CacheStats {
    let (mut read, mut denom) = (0u64, 0u64);
    let mut out = CacheStats::default();
    let per_million = |tokens: u64, price: f64| tokens as f64 * price / 1_000_000.0;
    for r in records {
        read += r.cache_read;
        denom += r.input + r.cache_write_5m + r.cache_write_1h + r.cache_read;
        let Some(p) = prices.get(&r.model) else {
            out.has_unpriced = true;
            continue;
        };
        out.gross_saved_usd += per_million(r.cache_read, p.input - p.cache_read);
        out.write_premium_usd +=
            per_million(r.cache_write_5m, p.cache_write_5m - p.input) + per_million(r.cache_write_1h, p.cache_write_1h - p.input);
    }
    out.hit_rate = if denom == 0 { 0.0 } else { read as f64 / denom as f64 };
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::default_price_table;
    use crate::test_support::record;
    use chrono::{TimeZone, Utc};

    fn at() -> chrono::DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, 0, 0, 0).unwrap()
    }

    fn opus55() -> UsageRecord {
        UsageRecord {
            input: 100_000,
            cache_write_5m: 200_000,
            cache_write_1h: 100_000,
            cache_read: 1_000_000,
            ..record("a", "claude-opus-5-5", at())
        }
    }

    #[test]
    fn opus_5_5_savings_use_the_real_price_table() {
        // Opus 5.5: 入力4、5分書き込み5、1時間書き込み8、読み出し0.2（100万トークンあたり）
        // 読み出し100万 × (4 - 0.2) = 3.8、割増は 20万 × (5 - 4) + 10万 × (8 - 4) = 0.2 + 0.4 = 0.6
        let s = cache_stats([&opus55()], &default_price_table());
        assert!((s.gross_saved_usd - 3.8).abs() < 1e-9, "{s:?}");
        assert!((s.write_premium_usd - 0.6).abs() < 1e-9, "{s:?}");
        assert!((s.net_saved_usd() - 3.2).abs() < 1e-9, "{s:?}");
        // 100万 ÷ (10万 + 20万 + 10万 + 100万)
        assert!((s.hit_rate - 1.0 / 1.4).abs() < 1e-12, "{s:?}");
        assert!(!s.has_unpriced);
    }

    #[test]
    fn output_tokens_do_not_enter_hit_rate() {
        // 出力が分母に入ると 1/3 にならない
        let r = UsageRecord { input: 1_000, output: 5_000_000, cache_read: 500, ..record("a", "claude-opus-5-5", at()) };
        let s = cache_stats([&r], &default_price_table());
        assert!((s.hit_rate - 500.0 / 1_500.0).abs() < 1e-12, "{s:?}");
    }

    #[test]
    fn unknown_model_is_skipped_for_money_but_flagged() {
        let unknown = UsageRecord { cache_read: 1_000_000, ..record("b", "claude-opus-9", at()) };
        let s = cache_stats([&opus55(), &unknown], &default_price_table());
        // 金額は Opus 5.5 の分だけ
        assert!((s.net_saved_usd() - 3.2).abs() < 1e-9, "{s:?}");
        assert!(s.has_unpriced);
        // ヒット率は単価のないモデルも数える: 200万 ÷ 240万
        assert!((s.hit_rate - 2.0 / 2.4).abs() < 1e-12, "{s:?}");
    }

    #[test]
    fn zero_denominator_gives_zero_hit_rate() {
        let only_output = UsageRecord { output: 10, ..record("a", "claude-opus-5-5", at()) };
        assert_eq!(cache_stats([&only_output], &default_price_table()), CacheStats::default());
        assert_eq!(cache_stats(std::iter::empty::<&UsageRecord>(), &default_price_table()).hit_rate, 0.0);
    }

    #[test]
    fn expensive_writes_can_make_net_negative() {
        // 書き込み（1時間）だけで読み出しがなければ、割増の分だけ損になる: 100万 × (8 - 4) = 4
        let r = UsageRecord { cache_write_1h: 1_000_000, ..record("a", "claude-opus-5-5", at()) };
        let s = cache_stats([&r], &default_price_table());
        assert!((s.net_saved_usd() + 4.0).abs() < 1e-9, "{s:?}");
        assert_eq!(s.hit_rate, 0.0);
    }
}
