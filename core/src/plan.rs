use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanInfo {
    /// "Claude Pro" など
    pub name: String,
    /// 月額の既定値（米ドル）。分からなければ None
    pub monthly_usd: Option<f64>,
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|h| h.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// 認証情報の subscriptionType と rateLimitTier からプランを判定する
pub fn detect_plan(subscription_type: &str, rate_limit_tier: Option<&str>) -> PlanInfo {
    let tier = rate_limit_tier.unwrap_or("");
    let (name, monthly_usd) = match subscription_type {
        "pro" => ("Claude Pro".to_string(), Some(20.0)),
        "max" if tier.contains("20x") => ("Claude Max 20x".to_string(), Some(200.0)),
        "max" if tier.contains("5x") => ("Claude Max 5x".to_string(), Some(100.0)),
        "max" => ("Claude Max".to_string(), None),
        other => (capitalize(other), None),
    };
    PlanInfo { name, monthly_usd }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_known_plans() {
        assert_eq!(detect_plan("pro", Some("default_claude_ai")), PlanInfo { name: "Claude Pro".into(), monthly_usd: Some(20.0) });
        assert_eq!(detect_plan("max", Some("default_claude_max_20x")), PlanInfo { name: "Claude Max 20x".into(), monthly_usd: Some(200.0) });
        assert_eq!(detect_plan("max", Some("default_claude_max_5x")), PlanInfo { name: "Claude Max 5x".into(), monthly_usd: Some(100.0) });
    }

    #[test]
    fn unknown_tiers_and_types_have_no_monthly() {
        assert_eq!(detect_plan("max", Some("default_claude_max_99y")), PlanInfo { name: "Claude Max".into(), monthly_usd: None });
        assert_eq!(detect_plan("max", None).monthly_usd, None);
        assert_eq!(detect_plan("team", None), PlanInfo { name: "Team".into(), monthly_usd: None });
    }
}
