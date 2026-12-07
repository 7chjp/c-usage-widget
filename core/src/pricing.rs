use crate::record::UsageRecord;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// 100万トークンあたりの米ドル単価
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelPrice {
    pub input: f64,
    pub output: f64,
    pub cache_write_5m: f64,
    pub cache_write_1h: f64,
    pub cache_read: f64,
    /// 入力側が `high_above_tokens` を超える応答に、応答まるごと適用する単価（Haiku 5.5 のように長さで単価が変わるモデルだけ）
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub high: Option<Box<ModelPrice>>,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub high_above_tokens: u64,
}

fn is_zero(v: &u64) -> bool {
    *v == 0
}

impl ModelPrice {
    /// キャッシュの書き込みは入力単価に公式の倍率を掛けて作る（5分1.25倍、1時間2倍）。
    /// 読み出しはモデルで倍率が違う（多くは0.1倍、Opus 5.5 と Sonnet 5.5 は0.05倍、Fable 5.1 と 5.2 は0.025倍）ので単価をそのまま渡す
    pub fn new(input: f64, output: f64, cache_read: f64) -> Self {
        Self { input, output, cache_write_5m: input * 1.25, cache_write_1h: input * 2.0, cache_read, high: None, high_above_tokens: 0 }
    }

    /// 入力側（入力、キャッシュ書き込み、キャッシュ読み出しの合計）が `above_tokens` を超える応答は、まるごと `high` の単価で計算する
    pub fn with_high_tier(mut self, above_tokens: u64, high: ModelPrice) -> Self {
        self.high = Some(Box::new(high));
        self.high_above_tokens = above_tokens;
        self
    }
}

pub type PriceTable = BTreeMap<String, ModelPrice>;

/// default_price_table の単価の時点
pub const PRICE_AS_OF: &str = "2026-12-06";

/// 2026-12-06 時点の Anthropic 公式価格（入力、出力、キャッシュ読み出し。100万トークンあたりの米ドル）
pub fn default_price_table() -> PriceTable {
    [
        ("claude-fable-5-2", 8.0, 40.0, 0.20),
        ("claude-fable-5-1", 10.0, 50.0, 0.25),
        ("claude-fable-5", 10.0, 50.0, 1.0),
        ("claude-opus-5-5", 4.0, 20.0, 0.20),
        ("claude-opus-5", 5.0, 25.0, 0.50),
        ("claude-opus-4-8", 5.0, 25.0, 0.50),
        ("claude-opus-4-5", 5.0, 25.0, 0.50),
        ("claude-opus-4-5-20251101", 5.0, 25.0, 0.50),
        ("claude-opus-4-1", 15.0, 75.0, 1.50),
        ("claude-opus-4-1-20250805", 15.0, 75.0, 1.50),
        ("claude-opus-4", 15.0, 75.0, 1.50),
        ("claude-opus-4-20250514", 15.0, 75.0, 1.50),
        ("claude-opus-4-7", 5.0, 25.0, 0.50),
        ("claude-opus-4-6", 5.0, 25.0, 0.50),
        ("claude-sonnet-5-5", 2.0, 10.0, 0.10),
        ("claude-sonnet-5", 2.0, 10.0, 0.20),
        ("claude-sonnet-4-6", 3.0, 15.0, 0.30),
        ("claude-sonnet-4-5", 3.0, 15.0, 0.30),
        ("claude-sonnet-4-5-20250929", 3.0, 15.0, 0.30),
        ("claude-sonnet-4", 3.0, 15.0, 0.30),
        ("claude-sonnet-4-20250514", 3.0, 15.0, 0.30),
        ("claude-haiku-4-5", 1.0, 5.0, 0.10),
        ("claude-haiku-4-5-20251001", 1.0, 5.0, 0.10),
    ]
    .into_iter()
    .map(|(model, input, output, read)| (model.to_string(), ModelPrice::new(input, output, read)))
    .chain([(
        // Haiku 5.5 は応答の入力側が10万トークンを超えると、その応答まるごとが高い単価になる
        "claude-haiku-5-5".to_string(),
        ModelPrice::new(0.10, 0.50, 0.01).with_high_tier(HAIKU_5_5_TIER_TOKENS, ModelPrice::new(0.50, 2.50, 0.05)),
    )])
    .collect()
}

/// Haiku 5.5 の単価が切り替わる入力側のトークン数（これを超えると高い単価）
const HAIKU_5_5_TIER_TOKENS: u64 = 100_000;

/// 以前の版が config.json に書き込んでいた既定の単価。保存された単価がこれと同じなら、利用者が変えたものではないので捨てて今の既定値を使う
/// （以前は Opus 5.5 のキャッシュ読み出しを0.1倍で計算していて、保存された値が残ると直しが届かない）。
/// 今の版は既定と違うモデルだけを書くので、これは以前の版が書いた表を直すためだけに使う
pub fn is_old_default_price(model: &str, p: &ModelPrice) -> bool {
    let old = |input: f64, output: f64| ModelPrice::new(input, output, input * 0.1);
    let expected = match model {
        "claude-opus-5-5" => old(4.0, 20.0),
        "claude-opus-5" | "claude-opus-4-8" => old(5.0, 25.0),
        "claude-sonnet-5" => old(2.0, 10.0),
        // Sonnet 5.5 は読み出しを0.1倍（0.20）で保存していたが、公式は0.05倍（0.10）
        "claude-sonnet-5-5" => old(2.0, 10.0),
        "claude-haiku-4-5" | "claude-haiku-4-5-20251001" => old(1.0, 5.0),
        _ => return false,
    };
    *p == expected
}

/// 応答に適用する単価。入力側が閾値を超える応答は、まるごと高い単価（ちょうど閾値は低い単価）
pub fn price_for<'a>(rec: &UsageRecord, table: &'a PriceTable) -> Option<&'a ModelPrice> {
    let p = table.get(&rec.model)?;
    match &p.high {
        Some(high) if rec.input_side_tokens() > p.high_above_tokens => Some(high.as_ref()),
        _ => Some(p),
    }
}

pub fn cost_usd(rec: &UsageRecord, table: &PriceTable) -> Option<f64> {
    let p = price_for(rec, table)?;
    let per_token = |tokens: u64, price: f64| tokens as f64 * price / 1_000_000.0;
    Some(
        per_token(rec.input, p.input)
            + per_token(rec.output, p.output)
            + per_token(rec.cache_write_5m, p.cache_write_5m)
            + per_token(rec.cache_write_1h, p.cache_write_1h)
            + per_token(rec.cache_read, p.cache_read),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::UsageRecord;
    use chrono::{TimeZone, Utc};

    fn million_each(model: &str) -> UsageRecord {
        UsageRecord {
            input: 1_000_000,
            output: 1_000_000,
            cache_write_5m: 1_000_000,
            cache_write_1h: 1_000_000,
            cache_read: 1_000_000,
            ..crate::test_support::record("m", model, Utc.with_ymd_and_hms(2026, 9, 27, 0, 0, 0).unwrap())
        }
    }

    #[test]
    fn prices_each_token_kind_separately() {
        // Opus 5.5: 入力4、出力20、5分書き込み5、1時間書き込み8、読み出し0.2（0.05倍）
        let c = cost_usd(&million_each("claude-opus-5-5"), &default_price_table()).unwrap();
        assert!((c - 37.2).abs() < 1e-9, "{c}");
        // Sonnet 5.5: 入力2、出力10、5分書き込み2.5、1時間書き込み4、読み出し0.1（0.05倍）
        let s = cost_usd(&million_each("claude-sonnet-5-5"), &default_price_table()).unwrap();
        assert!((s - (2.0 + 10.0 + 2.5 + 4.0 + 0.1)).abs() < 1e-9, "{s}");
    }

    #[test]
    fn fable_5_2_and_older_models_are_priced() {
        let t = default_price_table();
        // Fable 5.2: 8 + 40 + 10 + 16 + 0.2
        let f = cost_usd(&million_each("claude-fable-5-2"), &t).unwrap();
        assert!((f - 74.2).abs() < 1e-9, "{f}");
        // Opus 4.1: 15 + 75 + 18.75 + 30 + 1.5
        let o = cost_usd(&million_each("claude-opus-4-1"), &t).unwrap();
        assert!((o - 140.25).abs() < 1e-9, "{o}");
        // 日付つきの id も同じ単価
        let d = cost_usd(&million_each("claude-sonnet-4-5-20250929"), &t).unwrap();
        let n = cost_usd(&million_each("claude-sonnet-4-5"), &t).unwrap();
        assert!((d - 3.0 - 15.0 - 3.75 - 6.0 - 0.3).abs() < 1e-9 && d == n, "{d}");
    }

    fn haiku_rec(input: u64, write_5m: u64, read: u64) -> UsageRecord {
        UsageRecord {
            input,
            output: 1_000_000,
            cache_write_5m: write_5m,
            cache_read: read,
            ..crate::test_support::record("h", "claude-haiku-5-5", Utc.with_ymd_and_hms(2026, 12, 6, 0, 0, 0).unwrap())
        }
    }

    #[test]
    fn haiku_5_5_low_tier_up_to_threshold() {
        let t = default_price_table();
        // 入力側がちょうど10万は低い単価: 入力30k*0.10 + 書き込み30k*0.125 + 読み出し40k*0.01 + 出力1M*0.50
        let c = cost_usd(&haiku_rec(30_000, 30_000, 40_000), &t).unwrap();
        let want = 0.03 * 0.10 + 0.03 * 0.125 + 0.04 * 0.01 + 0.50;
        assert!((c - want).abs() < 1e-9, "{c}");
    }

    #[test]
    fn haiku_5_5_high_tier_bills_whole_request() {
        let t = default_price_table();
        // 入力側10万1トークン（読み出しだけで超える）は、出力も含めてまるごと高い単価
        let c = cost_usd(&haiku_rec(1, 0, 100_000), &t).unwrap();
        let want = 1.0 * 0.50 / 1e6 + 0.1 * 0.05 + 2.50;
        assert!((c - want).abs() < 1e-9, "{c}");
        // キャッシュ書き込みの分も入力側に数える
        let w = cost_usd(&haiku_rec(0, 100_001, 0), &t).unwrap();
        assert!((w - (0.100001 * 0.625 + 2.50)).abs() < 1e-9, "{w}");
    }

    #[test]
    fn unknown_model_has_no_price() {
        assert_eq!(cost_usd(&million_each("claude-opus-9"), &default_price_table()), None);
    }

    #[test]
    fn default_table_covers_models_seen_in_logs() {
        let t = default_price_table();
        for m in ["claude-opus-5-5", "claude-opus-5", "claude-opus-4-8", "claude-sonnet-5-5", "claude-sonnet-5", "claude-haiku-4-5-20251001", "claude-fable-5-2", "claude-haiku-5-5"] {
            assert!(t.contains_key(m), "{m}");
        }
    }

    #[test]
    fn old_saved_sonnet_5_5_default_is_recognized() {
        // 以前の既定（読み出し0.20）は捨て、今の既定（0.10）は変えた値ではない
        assert!(is_old_default_price("claude-sonnet-5-5", &ModelPrice::new(2.0, 10.0, 0.2)));
        assert!(!is_old_default_price("claude-sonnet-5-5", &ModelPrice::new(2.0, 10.0, 0.15)));
    }

    #[test]
    fn haiku_5_5_tier_survives_config_round_trip() {
        let p = default_price_table().remove("claude-haiku-5-5").unwrap();
        let back: ModelPrice = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
        assert_eq!(back, p);
        // 段階のない単価は以前の形のまま読め、書き出しに high を出さない
        let old: ModelPrice = serde_json::from_str(r#"{"input":1.0,"output":5.0,"cacheWrite5m":1.25,"cacheWrite1h":2.0,"cacheRead":0.1}"#).unwrap();
        assert_eq!(old, ModelPrice::new(1.0, 5.0, 0.1));
        assert!(!serde_json::to_string(&old).unwrap().contains("high"));
    }

    #[test]
    fn old_saved_defaults_are_recognized() {
        let stale = ModelPrice::new(4.0, 20.0, 0.4);
        assert!(is_old_default_price("claude-opus-5-5", &stale));
        // 利用者が変えた値は残す
        assert!(!is_old_default_price("claude-opus-5-5", &ModelPrice::new(4.0, 20.0, 0.3)));
        assert!(!is_old_default_price("claude-unknown", &stale));
    }
}
