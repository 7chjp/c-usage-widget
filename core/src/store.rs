use crate::record::{Compaction, UsageRecord};
use std::collections::HashMap;

/// message.id をキーにした表。同じ id は後から来たもので上書きする。
#[derive(Debug, Default)]
pub struct RecordStore {
    by_id: HashMap<String, UsageRecord>,
    /// 会話ごとの題名と、それが利用者の付けた題名かどうか
    titles: HashMap<String, (String, bool)>,
    /// 圧縮の境界。uuid をキーにして重複を除く
    compactions: HashMap<String, Compaction>,
}

impl RecordStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn upsert(&mut self, rec: UsageRecord) {
        self.by_id.insert(rec.id.clone(), rec);
    }

    pub fn upsert_compaction(&mut self, c: Compaction) {
        self.compactions.insert(c.uuid.clone(), c);
    }

    pub fn compactions(&self) -> impl Iterator<Item = &Compaction> {
        self.compactions.values()
    }

    pub fn get(&self, id: &str) -> Option<&UsageRecord> {
        self.by_id.get(id)
    }

    pub fn len(&self) -> usize {
        self.by_id.len()
    }

    pub fn is_empty(&self) -> bool {
        self.by_id.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &UsageRecord> {
        self.by_id.values()
    }

    /// 利用者が付けた題名を優先する。自動の題名は、利用者の題名がないときだけ、後から来たもので上書きする
    pub fn set_title(&mut self, session_id: String, title: String, custom: bool) {
        let keep_custom = !custom && self.titles.get(&session_id).is_some_and(|(_, c)| *c);
        if !keep_custom {
            self.titles.insert(session_id, (title, custom));
        }
    }

    /// 走査の結果の保存用に、応答と題名と圧縮の境界をすべて取り出す
    pub fn to_parts(&self) -> (Vec<UsageRecord>, HashMap<String, (String, bool)>, Vec<Compaction>) {
        (self.by_id.values().cloned().collect(), self.titles.clone(), self.compactions.values().cloned().collect())
    }

    /// 保存しておいた応答と題名と圧縮の境界から作り直す
    pub fn from_parts(records: Vec<UsageRecord>, titles: HashMap<String, (String, bool)>, compactions: Vec<Compaction>) -> Self {
        Self {
            by_id: records.into_iter().map(|r| (r.id.clone(), r)).collect(),
            titles,
            compactions: compactions.into_iter().map(|c| (c.uuid.clone(), c)).collect(),
        }
    }

    /// 会話ごとの題名の表（sessionId → 題名）
    pub fn titles(&self) -> HashMap<String, String> {
        self.titles.iter().map(|(k, (t, _))| (k.clone(), t.clone())).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::{parse_line, ParsedLine};
    use crate::test_support::assistant_line;

    fn rec(id: &str, output: u64) -> crate::record::UsageRecord {
        match parse_line(&assistant_line(id, "claude-opus-5", "2026-09-27T00:00:00Z", output)) {
            ParsedLine::Record(r) => r,
            _ => unreachable!(),
        }
    }

    #[test]
    fn later_upsert_replaces_same_id() {
        let mut s = RecordStore::new();
        s.upsert(rec("a", 4));
        s.upsert(rec("a", 348));
        s.upsert(rec("b", 1));
        assert_eq!(s.len(), 2);
        assert_eq!(s.get("a").unwrap().output, 348);
    }

    #[test]
    fn same_compaction_uuid_is_stored_once() {
        let mut s = RecordStore::new();
        let line = r#"{"type":"system","subtype":"compact_boundary","uuid":"u1","sessionId":"s1","timestamp":"2026-09-27T00:00:00Z","compactMetadata":{"trigger":"auto","preTokens":300000}}"#;
        for _ in 0..2 {
            match parse_line(line) {
                ParsedLine::Compact(c) => s.upsert_compaction(c),
                other => panic!("{other:?}"),
            }
        }
        assert_eq!(s.compactions().count(), 1);
    }

    #[test]
    fn custom_title_wins_over_ai_title() {
        let mut s = RecordStore::new();
        s.set_title("s1".into(), "自動1".into(), false);
        s.set_title("s1".into(), "自動2".into(), false);
        assert_eq!(s.titles().get("s1").map(String::as_str), Some("自動2"));
        s.set_title("s1".into(), "手で付けた".into(), true);
        s.set_title("s1".into(), "自動3".into(), false);
        assert_eq!(s.titles().get("s1").map(String::as_str), Some("手で付けた"));
    }
}
