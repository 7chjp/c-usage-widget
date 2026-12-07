use std::path::PathBuf;
use std::time::Duration;
use usage_core::credentials::{parse_credentials, Credential};
use usage_core::quota::{issue_for_status, parse_usage_response, QuotaIssue, QuotaWindow};

const USAGE_URL: &str = "https://api.anthropic.com/api/oauth/usage";

pub fn load_credentials(claude_dirs: &[PathBuf]) -> Vec<Credential> {
    claude_dirs
        .iter()
        .filter_map(|d| std::fs::read_to_string(d.join(".credentials.json")).ok())
        .filter_map(|text| parse_credentials(&text))
        .collect()
}

/// トークンは読むだけ。401 は期限切れとして扱い、更新はしない。429 と 403 はそれぞれの問題として返す
pub async fn fetch(token: &str) -> Result<Vec<QuotaWindow>, QuotaIssue> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(15))
        .user_agent("c-usage-widget/0.1")
        .build()
        .map_err(|_| QuotaIssue::NetworkError)?;
    let resp = client
        .get(USAGE_URL)
        .bearer_auth(token)
        .header("anthropic-beta", "oauth-2025-04-20")
        .send()
        .await
        .map_err(|_| QuotaIssue::NetworkError)?;
    match resp.status().as_u16() {
        200 => {
            let body = resp.text().await.map_err(|_| QuotaIssue::NetworkError)?;
            parse_usage_response(&body)
        }
        status => Err(issue_for_status(status)),
    }
}
