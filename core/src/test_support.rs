use crate::record::UsageRecord;
use chrono::{DateTime, Utc};

/// Claude Code の assistant 行を最小構成で作る。入力は10トークン固定。
pub fn assistant_line(id: &str, model: &str, ts: &str, output: u64) -> String {
    format!(
        r#"{{"type":"assistant","timestamp":"{ts}","message":{{"id":"{id}","model":"{model}","usage":{{"input_tokens":10,"output_tokens":{output},"cache_creation_input_tokens":0,"cache_read_input_tokens":0}}}}}}"#
    )
}

/// assistant_line の先頭に項目を足す。fields は `"isSidechain":true` のように JSON の項目を書く
pub fn with_fields(line: &str, fields: &str) -> String {
    line.replacen("{\"type\"", &format!("{{{fields},\"type\""), 1)
}

/// トークンがすべて0の、メインの応答。必要な項目は構造体更新記法で上書きする
pub fn record(id: &str, model: &str, ts: DateTime<Utc>) -> UsageRecord {
    UsageRecord {
        id: id.into(),
        model: model.into(),
        timestamp: ts,
        input: 0,
        output: 0,
        cache_write_5m: 0,
        cache_write_1h: 0,
        cache_read: 0,
        is_sidechain: false,
        session_id: None,
        cwd: None,
        agent_type: None,
        agent_id: None,
    }
}
