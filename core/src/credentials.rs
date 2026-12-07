use crate::plan::{detect_plan, PlanInfo};
use crate::quota::QuotaIssue;
use chrono::{DateTime, TimeZone, Utc};
use std::fmt;

#[derive(Clone, PartialEq)]
pub struct Credential {
    pub access_token: String,
    pub expires_at: DateTime<Utc>,
    pub subscription_type: Option<String>,
    pub rate_limit_tier: Option<String>,
}

impl fmt::Debug for Credential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Credential")
            .field("access_token", &"<redacted>")
            .field("expires_at", &self.expires_at)
            .field("subscription_type", &self.subscription_type)
            .field("rate_limit_tier", &self.rate_limit_tier)
            .finish()
    }
}

/// .claude/.credentials.json の claudeAiOauth を読む。expiresAt はミリ秒の UNIX 時刻。
pub fn parse_credentials(json: &str) -> Option<Credential> {
    let v: serde_json::Value = serde_json::from_str(json).ok()?;
    let o = v.get("claudeAiOauth")?;
    let access_token = o.get("accessToken")?.as_str()?.to_string();
    let expires_at = Utc.timestamp_millis_opt(o.get("expiresAt")?.as_i64()?).single()?;
    let subscription_type = o
        .get("subscriptionType")
        .and_then(|s| s.as_str())
        .map(str::to_string);
    let rate_limit_tier = o
        .get("rateLimitTier")
        .and_then(|s| s.as_str())
        .map(str::to_string);
    Some(Credential { access_token, expires_at, subscription_type, rate_limit_tier })
}

/// 期限切れも含めて expiresAt が最も新しい認証情報からプランを読む
pub fn plan_of(candidates: &[Credential]) -> Option<PlanInfo> {
    let c = candidates.iter().max_by_key(|c| c.expires_at)?;
    Some(detect_plan(c.subscription_type.as_deref()?, c.rate_limit_tier.as_deref()))
}

/// 有効期限がいちばん遅いものを選ぶ。すべて期限切れなら API を呼ばずに TokenExpired を返す。
pub fn choose_token(candidates: Vec<Credential>, now: DateTime<Utc>) -> Result<Credential, QuotaIssue> {
    let freshest = candidates
        .into_iter()
        .max_by_key(|c| c.expires_at)
        .ok_or(QuotaIssue::NoCredentials)?;
    if freshest.expires_at <= now {
        Err(QuotaIssue::TokenExpired)
    } else {
        Ok(freshest)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;

    fn cred_json(token: &str, expires_ms: i64, plan: &str) -> String {
        format!(r#"{{"mcpOAuth":{{}},"claudeAiOauth":{{"accessToken":"{token}","refreshToken":"r","expiresAt":{expires_ms},"scopes":[],"subscriptionType":"{plan}"}}}}"#)
    }

    fn at(h: u32) -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, h, 0, 0).unwrap()
    }

    #[test]
    fn parses_millisecond_expiry_and_plan() {
        let c = parse_credentials(&cred_json("tok-a", at(10).timestamp_millis(), "pro")).unwrap();
        assert_eq!(c.expires_at, at(10));
        assert_eq!(c.subscription_type.as_deref(), Some("pro"));
    }

    #[test]
    fn debug_output_hides_token() {
        let c = parse_credentials(&cred_json("secret-token-value", at(10).timestamp_millis(), "pro")).unwrap();
        assert!(!format!("{c:?}").contains("secret-token-value"));
    }

    #[test]
    fn picks_the_latest_unexpired_credential() {
        let old = parse_credentials(&cred_json("old", at(1).timestamp_millis(), "pro")).unwrap();
        let new = parse_credentials(&cred_json("new", at(20).timestamp_millis(), "pro")).unwrap();
        assert_eq!(choose_token(vec![old, new], at(12)).unwrap().access_token, "new");
    }

    #[test]
    fn all_expired_means_token_expired_without_calling_api() {
        let old = parse_credentials(&cred_json("old", at(1).timestamp_millis(), "pro")).unwrap();
        assert_eq!(choose_token(vec![old], at(12)).unwrap_err(), QuotaIssue::TokenExpired);
        assert_eq!(choose_token(vec![], at(12)).unwrap_err(), QuotaIssue::NoCredentials);
    }

    fn cred_with_tier(token: &str, expires_ms: i64, plan: &str, tier: &str) -> Credential {
        let json = cred_json(token, expires_ms, plan)
            .replace(r#""subscriptionType""#, &format!(r#""rateLimitTier":"{tier}","subscriptionType""#));
        parse_credentials(&json).unwrap()
    }

    #[test]
    fn reads_rate_limit_tier() {
        let c = cred_with_tier("t", at(10).timestamp_millis(), "max", "default_claude_max_20x");
        assert_eq!(c.rate_limit_tier.as_deref(), Some("default_claude_max_20x"));
    }

    #[test]
    fn plan_comes_from_the_newest_even_if_expired() {
        let old = cred_with_tier("a", at(1).timestamp_millis(), "pro", "default_claude_ai");
        let newer = cred_with_tier("b", at(2).timestamp_millis(), "max", "default_claude_max_5x");
        // at(12) の時点で両方とも期限切れでも、プランは読める
        assert_eq!(choose_token(vec![old.clone(), newer.clone()], at(12)).unwrap_err(), QuotaIssue::TokenExpired);
        assert_eq!(plan_of(&[old, newer]).unwrap().name, "Claude Max 5x");
        assert_eq!(plan_of(&[]), None);
    }

    #[test]
    fn ignores_files_without_claude_oauth() {
        assert!(parse_credentials(r#"{"mcpOAuth":{}}"#).is_none());
        assert!(parse_credentials("not json").is_none());
    }
}
