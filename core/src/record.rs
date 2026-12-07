use chrono::{DateTime, Utc};
use serde::Deserialize;

/// 応答1件ぶんの使用量。同じ id の行は後の行で上書きされる。
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct UsageRecord {
    pub id: String,
    pub model: String,
    pub timestamp: DateTime<Utc>,
    pub input: u64,
    pub output: u64,
    pub cache_write_5m: u64,
    pub cache_write_1h: u64,
    pub cache_read: u64,
    /// 真ならサブエージェントの応答
    pub is_sidechain: bool,
    /// 会話の sessionId。サブエージェントの行にも親の会話の値が入る
    pub session_id: Option<String>,
    /// 応答した時点の作業ディレクトリ。同じ id の行は最後の行の値になる
    pub cwd: Option<String>,
    /// サブエージェントの種類（行の attributionAgent）。メインの応答は None
    #[serde(default)]
    pub agent_type: Option<String>,
    /// サブエージェントの起動ごとの識別子（行の agentId）。メインの応答は None
    #[serde(default)]
    pub agent_id: Option<String>,
}

/// 会話の圧縮（compact_boundary）1 件。uuid で重複を除く
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Compaction {
    pub uuid: String,
    pub session_id: String,
    pub timestamp: DateTime<Utc>,
    pub is_sidechain: bool,
    /// "auto" か "manual"
    pub trigger: String,
    /// 圧縮の直前の入力側トークン
    pub pre_tokens: u64,
    pub post_tokens: Option<u64>,
}

impl UsageRecord {
    pub fn total_tokens(&self) -> u64 {
        self.input + self.output + self.cache_write_5m + self.cache_write_1h + self.cache_read
    }

    /// 1回の応答の入力側（入力、キャッシュ書き込み、キャッシュ読み出し）
    pub fn input_side_tokens(&self) -> u64 {
        self.input + self.cache_write_5m + self.cache_write_1h + self.cache_read
    }
}

#[derive(Debug, PartialEq)]
pub enum ParsedLine {
    Record(UsageRecord),
    /// 会話の題名。custom は利用者が付けた題名（custom-title）、偽なら自動の題名（ai-title）
    Title { session_id: String, title: String, custom: bool },
    /// 圧縮の境界（type が system、subtype が compact_boundary）
    Compact(Compaction),
    Skip,
    Malformed,
}

#[derive(Deserialize)]
struct RawLine {
    #[serde(rename = "type")]
    kind: Option<String>,
    timestamp: Option<DateTime<Utc>>,
    #[serde(rename = "isApiErrorMessage", default)]
    is_api_error: bool,
    #[serde(rename = "isSidechain", default)]
    is_sidechain: Option<bool>,
    #[serde(rename = "sessionId", default)]
    session_id: Option<String>,
    #[serde(default)]
    cwd: Option<String>,
    #[serde(rename = "customTitle", default)]
    custom_title: Option<String>,
    #[serde(rename = "aiTitle", default)]
    ai_title: Option<String>,
    #[serde(rename = "attributionAgent", default)]
    attribution_agent: Option<String>,
    #[serde(rename = "agentId", default)]
    agent_id: Option<String>,
    #[serde(default)]
    subtype: Option<String>,
    #[serde(default)]
    uuid: Option<String>,
    #[serde(rename = "compactMetadata", default)]
    compact_metadata: Option<RawCompactMetadata>,
    message: Option<RawMessage>,
}

#[derive(Deserialize)]
struct RawCompactMetadata {
    #[serde(default)]
    trigger: Option<String>,
    #[serde(rename = "preTokens", default)]
    pre_tokens: Option<u64>,
    #[serde(rename = "postTokens", default)]
    post_tokens: Option<u64>,
}

#[derive(Deserialize)]
struct RawMessage {
    id: Option<String>,
    model: Option<String>,
    usage: Option<RawUsage>,
}

#[derive(Deserialize)]
struct RawUsage {
    #[serde(default)]
    input_tokens: Option<u64>,
    #[serde(default)]
    output_tokens: Option<u64>,
    #[serde(default)]
    cache_creation_input_tokens: Option<u64>,
    #[serde(default)]
    cache_read_input_tokens: Option<u64>,
    #[serde(default)]
    cache_creation: Option<RawCacheCreation>,
}

#[derive(Deserialize)]
struct RawCacheCreation {
    #[serde(default)]
    ephemeral_5m_input_tokens: Option<u64>,
    #[serde(default)]
    ephemeral_1h_input_tokens: Option<u64>,
}

pub fn parse_line(line: &str) -> ParsedLine {
    let raw: RawLine = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(_) => return ParsedLine::Malformed,
    };
    let title = match raw.kind.as_deref() {
        Some("custom-title") => raw.custom_title.clone().map(|t| (t, true)),
        Some("ai-title") => raw.ai_title.clone().map(|t| (t, false)),
        _ => None,
    };
    if let Some((title, custom)) = title {
        return match raw.session_id {
            Some(session_id) if !title.trim().is_empty() => ParsedLine::Title { session_id, title: title.trim().to_string(), custom },
            _ => ParsedLine::Skip,
        };
    }
    if raw.kind.as_deref() == Some("system") && raw.subtype.as_deref() == Some("compact_boundary") {
        return match (raw.uuid, raw.session_id, raw.timestamp, raw.compact_metadata) {
            (Some(uuid), Some(session_id), Some(timestamp), Some(m)) => ParsedLine::Compact(Compaction {
                uuid,
                session_id,
                timestamp,
                is_sidechain: raw.is_sidechain.unwrap_or(false),
                trigger: m.trigger.unwrap_or_else(|| "auto".to_string()),
                pre_tokens: m.pre_tokens.unwrap_or(0),
                post_tokens: m.post_tokens,
            }),
            _ => ParsedLine::Skip,
        };
    }
    if raw.kind.as_deref() != Some("assistant") || raw.is_api_error {
        return ParsedLine::Skip;
    }
    let (Some(msg), Some(timestamp)) = (raw.message, raw.timestamp) else {
        return ParsedLine::Skip;
    };
    let (Some(id), Some(model), Some(usage)) = (msg.id, msg.model, msg.usage) else {
        return ParsedLine::Skip;
    };
    if model == "<synthetic>" {
        return ParsedLine::Skip;
    }
    let breakdown = usage.cache_creation.as_ref().map(|c| {
        (
            c.ephemeral_5m_input_tokens.unwrap_or(0),
            c.ephemeral_1h_input_tokens.unwrap_or(0),
        )
    });
    let (cache_write_5m, cache_write_1h) = match breakdown {
        Some((m5, h1)) if m5 + h1 > 0 => (m5, h1),
        _ => (usage.cache_creation_input_tokens.unwrap_or(0), 0),
    };
    ParsedLine::Record(UsageRecord {
        id,
        model,
        timestamp,
        input: usage.input_tokens.unwrap_or(0),
        output: usage.output_tokens.unwrap_or(0),
        cache_write_5m,
        cache_write_1h,
        cache_read: usage.cache_read_input_tokens.unwrap_or(0),
        is_sidechain: raw.is_sidechain.unwrap_or(false),
        session_id: raw.session_id,
        cwd: raw.cwd,
        agent_type: raw.attribution_agent,
        agent_id: raw.agent_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{assistant_line, with_fields};

    fn record(line: &str) -> UsageRecord {
        match parse_line(line) {
            ParsedLine::Record(r) => r,
            other => panic!("expected record, got {other:?}"),
        }
    }

    #[test]
    fn parses_assistant_usage() {
        let r = record(&assistant_line("msg_1", "claude-opus-5-5", "2026-09-27T01:02:03.456Z", 348));
        assert_eq!(r.id, "msg_1");
        assert_eq!(r.model, "claude-opus-5-5");
        assert_eq!(r.output, 348);
        assert_eq!(r.input, 10);
        assert_eq!(r.timestamp.to_rfc3339(), "2026-09-27T01:02:03.456+00:00");
    }

    #[test]
    fn splits_cache_writes_by_ttl() {
        let line = r#"{"type":"assistant","timestamp":"2026-09-27T00:00:00Z","message":{"id":"m","model":"claude-sonnet-5","usage":{"input_tokens":1,"output_tokens":2,"cache_creation_input_tokens":300,"cache_read_input_tokens":4,"cache_creation":{"ephemeral_5m_input_tokens":100,"ephemeral_1h_input_tokens":200}}}}"#;
        let r = record(line);
        assert_eq!((r.cache_write_5m, r.cache_write_1h, r.cache_read), (100, 200, 4));
        assert_eq!(r.total_tokens(), 1 + 2 + 100 + 200 + 4);
    }

    #[test]
    fn treats_cache_write_without_breakdown_as_5m() {
        let line = r#"{"type":"assistant","timestamp":"2026-09-27T00:00:00Z","message":{"id":"m","model":"claude-sonnet-5","usage":{"input_tokens":0,"output_tokens":0,"cache_creation_input_tokens":300}}}"#;
        let r = record(line);
        assert_eq!((r.cache_write_5m, r.cache_write_1h), (300, 0));
    }

    #[test]
    fn tolerates_null_usage_fields() {
        let line = r#"{"type":"assistant","timestamp":"2026-09-27T00:00:00Z","message":{"id":"m","model":"claude-sonnet-5","usage":{"input_tokens":null,"output_tokens":5}}}"#;
        assert_eq!(record(line).output, 5);
    }

    #[test]
    fn skips_non_assistant_synthetic_and_api_errors() {
        assert_eq!(parse_line(r#"{"type":"user","timestamp":"2026-09-27T00:00:00Z"}"#), ParsedLine::Skip);
        assert_eq!(parse_line(&assistant_line("m", "<synthetic>", "2026-09-27T00:00:00Z", 1)), ParsedLine::Skip);
        let err = assistant_line("m", "claude-opus-5", "2026-09-27T00:00:00Z", 1)
            .replacen("{\"type\"", "{\"isApiErrorMessage\":true,\"type\"", 1);
        assert_eq!(parse_line(&err), ParsedLine::Skip);
    }

    #[test]
    fn reads_custom_and_ai_titles() {
        assert_eq!(
            parse_line(r#"{"type":"custom-title","sessionId":"s1","customTitle":" FL Plugin "}"#),
            ParsedLine::Title { session_id: "s1".into(), title: "FL Plugin".into(), custom: true }
        );
        assert_eq!(
            parse_line(r#"{"type":"ai-title","sessionId":"s1","aiTitle":"タブの整理"}"#),
            ParsedLine::Title { session_id: "s1".into(), title: "タブの整理".into(), custom: false }
        );
        assert_eq!(parse_line(r#"{"type":"ai-title","aiTitle":"x"}"#), ParsedLine::Skip);
        assert_eq!(parse_line(r#"{"type":"ai-title","sessionId":"s1","aiTitle":"  "}"#), ParsedLine::Skip);
    }

    #[test]
    fn reports_broken_json_as_malformed() {
        assert_eq!(parse_line(r#"{"type":"assist"#), ParsedLine::Malformed);
    }

    #[test]
    fn reads_role_session_and_cwd() {
        let line = with_fields(
            &assistant_line("m", "claude-sonnet-5", "2026-09-27T00:00:00Z", 1),
            r#""isSidechain":true,"sessionId":"s-1","cwd":"/home/u/work/projects/alpha""#,
        );
        let r = record(&line);
        assert!(r.is_sidechain);
        assert_eq!(r.session_id.as_deref(), Some("s-1"));
        assert_eq!(r.cwd.as_deref(), Some("/home/u/work/projects/alpha"));
    }

    #[test]
    fn missing_role_fields_mean_main_without_session() {
        let line = with_fields(
            &assistant_line("m", "claude-sonnet-5", "2026-09-27T00:00:00Z", 1),
            r#""isSidechain":null"#,
        );
        let r = record(&line);
        assert!(!r.is_sidechain);
        assert_eq!((r.session_id, r.cwd), (None, None));
    }

    #[test]
    fn subagent_line_fills_agent_fields_and_main_does_not() {
        let base = assistant_line("m", "claude-sonnet-5", "2026-09-27T00:00:00Z", 1);
        let sub = record(&with_fields(&base, r#""isSidechain":true,"attributionAgent":"Explore","agentId":"a1b2""#));
        assert_eq!((sub.agent_type.as_deref(), sub.agent_id.as_deref()), (Some("Explore"), Some("a1b2")));
        let main = record(&base);
        assert_eq!((main.agent_type, main.agent_id), (None, None));
    }

    #[test]
    fn old_cached_record_without_agent_fields_still_deserializes() {
        let json = r#"{"id":"m","model":"claude-sonnet-5","timestamp":"2026-09-27T00:00:00Z","input":1,"output":2,"cache_write_5m":0,"cache_write_1h":0,"cache_read":0,"is_sidechain":true,"session_id":"s","cwd":null}"#;
        let r: UsageRecord = serde_json::from_str(json).unwrap();
        assert_eq!((r.agent_type, r.agent_id), (None, None));
    }

    #[test]
    fn parses_compact_boundary() {
        let line = r#"{"type":"system","subtype":"compact_boundary","uuid":"u1","sessionId":"s1","isSidechain":false,"timestamp":"2026-09-27T00:00:00Z","compactMetadata":{"trigger":"auto","preTokens":228000,"postTokens":20000}}"#;
        match parse_line(line) {
            ParsedLine::Compact(c) => {
                assert_eq!((c.uuid.as_str(), c.session_id.as_str(), c.trigger.as_str(), c.pre_tokens, c.post_tokens, c.is_sidechain), ("u1", "s1", "auto", 228_000, Some(20_000), false));
            }
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn compact_boundary_without_metadata_is_skipped() {
        let line = r#"{"type":"system","subtype":"compact_boundary","uuid":"u1","sessionId":"s1","timestamp":"2026-09-27T00:00:00Z"}"#;
        assert_eq!(parse_line(line), ParsedLine::Skip);
        let other = r#"{"type":"system","subtype":"turn_duration","uuid":"u1","sessionId":"s1","timestamp":"2026-09-27T00:00:00Z"}"#;
        assert_eq!(parse_line(other), ParsedLine::Skip);
    }

    #[test]
    fn input_side_excludes_output() {
        let line = r#"{"type":"assistant","timestamp":"2026-09-27T00:00:00Z","message":{"id":"m","model":"claude-sonnet-5","usage":{"input_tokens":1,"output_tokens":1000,"cache_creation_input_tokens":30,"cache_read_input_tokens":400,"cache_creation":{"ephemeral_5m_input_tokens":10,"ephemeral_1h_input_tokens":20}}}}"#;
        assert_eq!(record(line).input_side_tokens(), 1 + 10 + 20 + 400);
    }
}
