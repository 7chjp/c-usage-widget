use serde::Serialize;

/// 米ドルと、それを円に換算した数値。表示の文字列は UI（ui/src/i18n.ts）が言語と通貨に応じて作る
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Money {
    pub usd: f64,
    /// usd × usdJpy。丸めない
    pub jpy: f64,
}

impl Money {
    pub fn new(usd: f64, usd_jpy: f64) -> Self {
        Self { usd, jpy: usd * usd_jpy }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Savings {
    pub monthly: Money,
    /// |API 換算額 - 月額|
    pub diff: Money,
    /// API 換算額が月額以上なら真（おトク）
    pub ahead: bool,
}

/// 月額が分からない（None か0以下）なら None
pub fn savings(api_usd: f64, monthly_usd: Option<f64>, usd_jpy: f64) -> Option<Savings> {
    let monthly = monthly_usd.filter(|m| *m > 0.0)?;
    Some(Savings {
        monthly: Money::new(monthly, usd_jpy),
        diff: Money::new((api_usd - monthly).abs(), usd_jpy),
        ahead: api_usd >= monthly,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_example_keeps_numbers() {
        let s = savings(1950.0, Some(20.0), 150.0).unwrap();
        assert_eq!(Money::new(1950.0, 150.0), Money { usd: 1950.0, jpy: 292_500.0 });
        assert_eq!(s.monthly.jpy, 3_000.0);
        assert_eq!(s.diff, Money { usd: 1930.0, jpy: 289_500.0 });
        assert!(s.ahead);
    }

    #[test]
    fn unknown_monthly_gives_no_savings() {
        assert_eq!(savings(1950.0, None, 150.0), None);
        assert_eq!(savings(1950.0, Some(0.0), 150.0), None);
    }

    #[test]
    fn below_monthly_is_not_ahead() {
        let s = savings(10.0, Some(20.0), 150.0).unwrap();
        assert!(!s.ahead);
        assert_eq!(s.diff.jpy, 1_500.0);
    }
}
