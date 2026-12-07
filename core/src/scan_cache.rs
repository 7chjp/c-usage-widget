//! 走査の結果（読み取り位置、応答、題名）の保存。次の起動では、保存した位置より後ろだけを読めば済む

use crate::record::{Compaction, UsageRecord};
use crate::scan::LogScanner;
use crate::store::RecordStore;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// 保存の形式の版。ログの読み方（record.rs の parse_line）を変えたら上げる。版が違う保存は捨てて全件読み直す
pub const CACHE_VERSION: u32 = 2;

#[derive(Debug, PartialEq, Serialize, Deserialize)]
pub struct ScanCache {
    pub version: u32,
    pub offsets: HashMap<PathBuf, u64>,
    pub records: Vec<UsageRecord>,
    pub titles: HashMap<String, (String, bool)>,
    #[serde(default)]
    pub compactions: Vec<Compaction>,
}

/// いまの走査の状態を保存用に写す。keep_after より前の応答は捨てる（Claude Code が古いログを消しても
/// 保存の中に残り続け、際限なく大きくならないようにするため。画面は最長90日と月ごとの記録しか使わない）。
/// 読み取り位置は消えたファイルの分を、題名は残す応答から参照されない会話の分を落とす
pub fn capture(scanner: &LogScanner, store: &RecordStore, keep_after: DateTime<Utc>) -> ScanCache {
    let (records, titles, compactions) = store.to_parts();
    let compactions = compactions.into_iter().filter(|c| c.timestamp >= keep_after).collect();
    let records: Vec<UsageRecord> = records.into_iter().filter(|r| r.timestamp >= keep_after).collect();
    let sessions: HashSet<&str> = records.iter().filter_map(|r| r.session_id.as_deref()).collect();
    let titles = titles.into_iter().filter(|(id, _)| sessions.contains(id.as_str())).collect();
    ScanCache { version: CACHE_VERSION, offsets: scanner.offsets_to_keep(), records, titles, compactions }
}

/// 保存を読む。ないか、壊れているか、版が違えば None（全件読み直す）
pub fn load_cache(path: &Path) -> Option<(LogScanner, RecordStore)> {
    let text = fs::read_to_string(path).ok()?;
    let cache: ScanCache = serde_json::from_str(&text).ok()?;
    if cache.version != CACHE_VERSION {
        return None;
    }
    Some((LogScanner::from_offsets(cache.offsets), RecordStore::from_parts(cache.records, cache.titles, cache.compactions)))
}

/// 一時ファイルに書いてから置き換える（途中で落ちても前の保存が残る）
pub fn save_cache(path: &Path, cache: &ScanCache) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let text = serde_json::to_string(cache).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    crate::config::write_synced(&tmp, text.as_bytes())?;
    fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::assistant_line;
    use chrono::TimeZone;
    use std::io::Write;

    const TS: &str = "2026-09-27T00:00:00Z";

    #[test]
    fn restored_scanner_reads_only_new_lines() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("projects");
        fs::create_dir_all(&logs).unwrap();
        let log = logs.join("a.jsonl");
        fs::write(&log, format!("{}\n", assistant_line("m1", "claude-sonnet-5", TS, 10))).unwrap();
        let mut scanner = LogScanner::new();
        let mut store = RecordStore::new();
        scanner.poll(&[logs.clone()], &mut store);
        let cache_path = dir.path().join("scan-cache.json");
        let long_ago = DateTime::parse_from_rfc3339("2026-01-01T00:00:00Z").unwrap().with_timezone(&Utc);
        save_cache(&cache_path, &capture(&scanner, &store, long_ago)).unwrap();

        let mut f = fs::OpenOptions::new().append(true).open(&log).unwrap();
        writeln!(f, "{}", assistant_line("m2", "claude-sonnet-5", TS, 20)).unwrap();
        let (mut scanner, mut store) = load_cache(&cache_path).unwrap();
        assert_eq!(store.len(), 1);
        let report = scanner.poll(&[logs], &mut store);
        // 保存した位置より後ろの1行だけを読む
        let appended = assistant_line("m2", "claude-sonnet-5", TS, 20).len() as u64 + 1;
        assert_eq!(report.bytes_read, appended);
        assert_eq!(store.len(), 2);
    }

    #[test]
    fn other_versions_and_broken_files_are_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("scan-cache.json");
        let old = ScanCache { version: CACHE_VERSION + 1, offsets: HashMap::new(), records: Vec::new(), titles: HashMap::new(), compactions: Vec::new() };
        save_cache(&p, &old).unwrap();
        assert!(load_cache(&p).is_none());
        fs::write(&p, "{ broken").unwrap();
        assert!(load_cache(&p).is_none());
        assert!(load_cache(&dir.path().join("missing.json")).is_none());
    }

    #[test]
    fn version_1_cache_is_discarded_and_rebuilt() {
        let dir = tempfile::tempdir().unwrap();
        let logs = dir.path().join("projects");
        fs::create_dir_all(&logs).unwrap();
        let sub = with_agent(&assistant_line("m1", "claude-sonnet-5", TS, 10));
        fs::write(logs.join("a.jsonl"), format!("{sub}\n")).unwrap();
        // 版 1 の保存（agent の項目がなく、応答は読み取り位置より先まで済んだことになっている）
        let p = dir.path().join("scan-cache.json");
        let old = format!(
            r#"{{"version":1,"offsets":{{"{}":{}}},"records":[{{"id":"m1","model":"claude-sonnet-5","timestamp":"{TS}","input":10,"output":10,"cache_write_5m":0,"cache_write_1h":0,"cache_read":0,"is_sidechain":true,"session_id":null,"cwd":null}}],"titles":{{}}}}"#,
            logs.join("a.jsonl").display(),
            sub.len() + 1
        );
        fs::write(&p, old).unwrap();
        assert!(load_cache(&p).is_none());
        // 捨てたあとは全件読み直し、agent の項目が入る
        let mut store = RecordStore::new();
        LogScanner::new().poll(&[logs], &mut store);
        assert_eq!(store.get("m1").unwrap().agent_type.as_deref(), Some("Explore"));
    }

    fn with_agent(line: &str) -> String {
        crate::test_support::with_fields(line, r#""isSidechain":true,"attributionAgent":"Explore","agentId":"a1""#)
    }

    #[test]
    fn compactions_survive_a_save_and_load() {
        let dir = tempfile::tempdir().unwrap();
        let mut store = RecordStore::new();
        let c = |u: &str, m| Compaction {
            uuid: u.into(),
            session_id: "s".into(),
            timestamp: Utc.with_ymd_and_hms(2026, m, 1, 0, 0, 0).unwrap(),
            is_sidechain: false,
            trigger: "auto".into(),
            pre_tokens: 1,
            post_tokens: None,
        };
        store.upsert_compaction(c("old", 5));
        store.upsert_compaction(c("new", 9));
        let p = dir.path().join("c.json");
        save_cache(&p, &capture(&LogScanner::new(), &store, Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap())).unwrap();
        let (_, loaded) = load_cache(&p).unwrap();
        assert_eq!(loaded.compactions().map(|c| c.uuid.as_str()).collect::<Vec<_>>(), ["new"]);
    }

    #[test]
    fn capture_drops_records_older_than_the_cutoff() {
        let mut store = RecordStore::new();
        let old = crate::test_support::record("old", "claude-sonnet-5", Utc.with_ymd_and_hms(2026, 5, 1, 0, 0, 0).unwrap());
        let new = crate::test_support::record("new", "claude-sonnet-5", Utc.with_ymd_and_hms(2026, 9, 1, 0, 0, 0).unwrap());
        store.upsert(old);
        store.upsert(new);
        let c = capture(&LogScanner::new(), &store, Utc.with_ymd_and_hms(2026, 6, 1, 0, 0, 0).unwrap());
        assert_eq!(c.records.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(), ["new"]);
    }

    #[test]
    fn capture_keeps_titles_only_for_sessions_of_kept_records() {
        let mut store = RecordStore::new();
        let at = |m| Utc.with_ymd_and_hms(2026, m, 1, 0, 0, 0).unwrap();
        let with_session = |id: &str, m, s: &str| UsageRecord {
            session_id: Some(s.to_string()),
            ..crate::test_support::record(id, "claude-sonnet-5", at(m))
        };
        store.upsert(with_session("old", 5, "s-old"));
        store.upsert(with_session("new", 9, "s-new"));
        for s in ["s-old", "s-new", "s-none"] {
            store.set_title(s.into(), format!("題名 {s}"), false);
        }
        let c = capture(&LogScanner::new(), &store, at(6));
        assert_eq!(c.titles.keys().collect::<Vec<_>>(), ["s-new"]);
    }
}
