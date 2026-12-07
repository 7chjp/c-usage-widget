use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum WindowKind {
    FiveHour,
    SevenDay,
    SevenDayOpus,
    SevenDaySonnet,
}

impl WindowKind {
    /// 表示順でもある
    pub const ALL: [WindowKind; 4] =
        [Self::FiveHour, Self::SevenDay, Self::SevenDayOpus, Self::SevenDaySonnet];

    pub fn api_key(self) -> &'static str {
        match self {
            Self::FiveHour => "five_hour",
            Self::SevenDay => "seven_day",
            Self::SevenDayOpus => "seven_day_opus",
            Self::SevenDaySonnet => "seven_day_sonnet",
        }
    }

    pub fn length(self) -> Duration {
        match self {
            Self::FiveHour => Duration::hours(5),
            _ => Duration::days(7),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct QuotaWindow {
    pub kind: WindowKind,
    /// 0〜100 の百分率。超過時は100を超えうる
    pub used_percent: f64,
    /// リセットの時刻。まだ使っていない枠では API が null を返す（そのときは予測もリセットの表示もしない）
    pub resets_at: Option<DateTime<Utc>>,
}

/// 使用量 API の utilization を百分率に直す倍率（docs/notes/2026-09-27-environment.md の実測で決定）
pub const UTILIZATION_TO_PERCENT: f64 = 1.0;

/// 使用率がこの値以上なら橙
pub const WARN_PERCENT: f64 = 75.0;
/// 使用率がこの値以上なら赤
pub const CRITICAL_PERCENT: f64 = 90.0;

/// 表示に使う使用率。API は上限を超えた枠で100を超える値を返すことがあるので 0〜100 に収める。数でなければ0
pub fn display_percent(used: f64) -> f64 {
    if used.is_finite() {
        used.clamp(0.0, 100.0)
    } else {
        0.0
    }
}

/// 使用率の色の段階。normal はテーマの強調色、warn は橙、critical は赤
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UsageLevel {
    Normal,
    Warn,
    Critical,
}

/// display_percent の値から段階を決める
pub fn usage_level(display: f64) -> UsageLevel {
    if display >= CRITICAL_PERCENT {
        UsageLevel::Critical
    } else if display >= WARN_PERCENT {
        UsageLevel::Warn
    } else {
        UsageLevel::Normal
    }
}

/// 枠の数字をどこから得たか
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuotaSource {
    /// まだ得ていない
    #[default]
    None,
    /// ログイン情報で使用量 API を呼んだ
    Token,
    /// Claude Code の statusLine が残した値
    Statusline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum QuotaIssue {
    /// ログイン情報を使わない設定で、statusline の値もまだ届いていない
    NoStatuslineData,
    TokenExpired,
    NetworkError,
    UnexpectedResponse,
    NoCredentials,
    /// 429。しばらく取得を控える
    RateLimited,
    /// 403
    Forbidden,
}

/// 200 以外の応答の状態コードを枠の問題に対応づける
pub fn issue_for_status(status: u16) -> QuotaIssue {
    match status {
        401 => QuotaIssue::TokenExpired,
        403 => QuotaIssue::Forbidden,
        429 => QuotaIssue::RateLimited,
        _ => QuotaIssue::NetworkError,
    }
}

pub fn parse_usage_response(body: &str) -> Result<Vec<QuotaWindow>, QuotaIssue> {
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|_| QuotaIssue::UnexpectedResponse)?;
    let windows: Vec<QuotaWindow> = WindowKind::ALL
        .into_iter()
        .filter_map(|kind| {
            let w = v.get(kind.api_key())?;
            let used = w.get("utilization")?.as_f64()?;
            // resets_at がない、null、読めない時刻でも、使用率は出す
            let resets_at = w
                .get("resets_at")
                .and_then(|r| r.as_str())
                .and_then(|r| DateTime::parse_from_rfc3339(r).ok())
                .map(|r| r.with_timezone(&Utc));
            Some(QuotaWindow { kind, used_percent: used * UTILIZATION_TO_PERCENT, resets_at })
        })
        .collect();
    if windows.is_empty() {
        Err(QuotaIssue::UnexpectedResponse)
    } else {
        Ok(windows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BODY: &str = r#"{
      "five_hour": {"utilization": 38.0, "resets_at": "2026-09-27T07:00:00.123+00:00"},
      "seven_day": {"utilization": 59.0, "resets_at": "2026-10-02T01:00:00+00:00"},
      "seven_day_opus": null,
      "seven_day_sonnet": {"utilization": 12.5, "resets_at": "2026-10-02T01:00:00Z"}
    }"#;

    #[test]
    fn reads_present_windows_in_fixed_order() {
        let ws = parse_usage_response(BODY).unwrap();
        let kinds: Vec<_> = ws.iter().map(|w| w.kind).collect();
        assert_eq!(kinds, [WindowKind::FiveHour, WindowKind::SevenDay, WindowKind::SevenDaySonnet]);
        assert!((ws[0].used_percent - 38.0 * UTILIZATION_TO_PERCENT).abs() < 1e-9);
        assert_eq!(ws[1].resets_at.unwrap().to_rfc3339(), "2026-10-02T01:00:00+00:00");
    }

    #[test]
    fn null_or_missing_resets_at_keeps_the_window() {
        let ws = parse_usage_response(
            r#"{"five_hour": {"utilization": 0.0, "resets_at": null}, "seven_day": {"utilization": 0.0}}"#,
        )
        .unwrap();
        let kinds: Vec<_> = ws.iter().map(|w| (w.kind, w.used_percent, w.resets_at)).collect();
        assert_eq!(kinds, [(WindowKind::FiveHour, 0.0, None), (WindowKind::SevenDay, 0.0, None)]);
    }

    #[test]
    fn rejects_unexpected_shapes() {
        assert_eq!(parse_usage_response("<html>"), Err(QuotaIssue::UnexpectedResponse));
        assert_eq!(parse_usage_response(r#"{"five_hour": {"pct": 1}}"#), Err(QuotaIssue::UnexpectedResponse));
    }

    #[test]
    fn maps_error_statuses() {
        assert_eq!(issue_for_status(401), QuotaIssue::TokenExpired);
        assert_eq!(issue_for_status(403), QuotaIssue::Forbidden);
        assert_eq!(issue_for_status(429), QuotaIssue::RateLimited);
        assert_eq!(issue_for_status(500), QuotaIssue::NetworkError);
        assert_eq!(serde_json::to_value(QuotaIssue::RateLimited).unwrap(), "rateLimited");
        assert_eq!(serde_json::to_value(QuotaIssue::Forbidden).unwrap(), "forbidden");
    }

    #[test]
    fn window_lengths() {
        assert_eq!(WindowKind::FiveHour.length(), Duration::hours(5));
        assert_eq!(WindowKind::SevenDayOpus.length(), Duration::days(7));
    }

    #[test]
    fn display_percent_clamps_and_rejects_non_numbers() {
        assert_eq!(display_percent(38.0), 38.0);
        assert_eq!(display_percent(104.0), 100.0);
        assert_eq!(display_percent(-3.0), 0.0);
        assert_eq!(display_percent(f64::NAN), 0.0);
        assert_eq!(display_percent(f64::INFINITY), 0.0);
    }

    #[test]
    fn usage_level_boundaries() {
        assert_eq!(usage_level(0.0), UsageLevel::Normal);
        assert_eq!(usage_level(74.9), UsageLevel::Normal);
        assert_eq!(usage_level(75.0), UsageLevel::Warn);
        assert_eq!(usage_level(89.9), UsageLevel::Warn);
        assert_eq!(usage_level(90.0), UsageLevel::Critical);
        assert_eq!(usage_level(display_percent(104.0)), UsageLevel::Critical);
        assert_eq!(serde_json::to_value(UsageLevel::Warn).unwrap(), "warn");
    }
}
