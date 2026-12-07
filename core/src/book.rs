use crate::config::{read_text, ReadText};
use crate::pricing::{cost_usd, PriceTable};
use crate::record::UsageRecord;
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TokenCounts {
    pub input: u64,
    pub output: u64,
    pub cache_write_5m: u64,
    pub cache_write_1h: u64,
    pub cache_read: u64,
}

impl TokenCounts {
    pub fn total(&self) -> u64 {
        self.input + self.output + self.cache_write_5m + self.cache_write_1h + self.cache_read
    }

    /// 応答1件の種類ごとのトークン量を足す
    pub fn add(&mut self, r: &UsageRecord) {
        self.input += r.input;
        self.output += r.output;
        self.cache_write_5m += r.cache_write_5m;
        self.cache_write_1h += r.cache_write_1h;
        self.cache_read += r.cache_read;
    }
}

/// 1つの期間（月か日）の、モデルごとのトークン量
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PeriodEntry {
    /// その期間のログが始まる時刻（その期間で最も早い応答の時刻）
    pub coverage_start: DateTime<Utc>,
    pub models: BTreeMap<String, TokenCounts>,
}

impl PeriodEntry {
    pub fn total_tokens(&self) -> u64 {
        self.models.values().map(TokenCounts::total).sum()
    }
}

/// キーは期間。monthly.json では "2026-09"、daily.json では "2026-09-28"（どちらも実行時の時差で決める）
pub type Book = BTreeMap<String, PeriodEntry>;

/// ログから期間×モデルごとのトークン量とカバー開始を計算する。key は現地の暦日から期間のキーを作る
pub fn compute_book<'a>(
    records: impl IntoIterator<Item = &'a UsageRecord>,
    tz: FixedOffset,
    key: impl Fn(NaiveDate) -> String,
) -> Book {
    let mut book = Book::new();
    for r in records {
        let entry = book
            .entry(key(r.timestamp.with_timezone(&tz).date_naive()))
            .or_insert_with(|| PeriodEntry { coverage_start: r.timestamp, models: BTreeMap::new() });
        entry.coverage_start = entry.coverage_start.min(r.timestamp);
        entry.models.entry(r.model.clone()).or_default().add(r);
    }
    book
}

/// 保存済みの期間に、計算値をフィールドごとの最大値で重ね、カバー開始は早いほうを採る
fn merge_max(saved: &PeriodEntry, computed: &PeriodEntry) -> PeriodEntry {
    let mut models = saved.models.clone();
    for (model, c) in &computed.models {
        let e = models.entry(model.clone()).or_default();
        e.input = e.input.max(c.input);
        e.output = e.output.max(c.output);
        e.cache_write_5m = e.cache_write_5m.max(c.cache_write_5m);
        e.cache_write_1h = e.cache_write_1h.max(c.cache_write_1h);
        e.cache_read = e.cache_read.max(c.cache_read);
    }
    PeriodEntry { coverage_start: saved.coverage_start.min(computed.coverage_start), models }
}

/// 保存済みと計算値を突き合わせる。キーが月でも日でも同じ規則で動く。
/// 保存済みの値は減らさない。保存済みにある期間はフィールドごとの最大値でマージし、保存済みにない期間はそのまま足す。
/// Claude Code は古いログをファイル単位で消すので、ログから数え直した値が小さくても、それは記録が減ったのではなくログが消えただけである
/// （期間の最初の応答を含むファイルだけが残ることもあるので、カバー開始の比較では判定できない）
pub fn reconcile(saved: &Book, computed: &Book) -> Book {
    let mut out = saved.clone();
    for (key, entry) in computed {
        let merged = match saved.get(key) {
            None => entry.clone(),
            Some(prev) => merge_max(prev, entry),
        };
        out.insert(key.clone(), merged);
    }
    out
}

/// 現在の単価表で換算する。単価表にないモデルを含めば has_unpriced が真
pub fn entry_cost(entry: &PeriodEntry, prices: &PriceTable) -> (f64, bool) {
    let mut total = 0.0;
    let mut unpriced = false;
    for (model, c) in &entry.models {
        let as_record = UsageRecord {
            id: String::new(),
            model: model.clone(),
            timestamp: entry.coverage_start,
            input: c.input,
            output: c.output,
            cache_write_5m: c.cache_write_5m,
            cache_write_1h: c.cache_write_1h,
            cache_read: c.cache_read,
            is_sidechain: false,
            session_id: None,
            cwd: None,
            agent_type: None,
            agent_id: None,
        };
        match cost_usd(&as_record, prices) {
            Some(v) => total += v,
            None => unpriced = true,
        }
    }
    (total, unpriced)
}

#[derive(Debug, Clone, PartialEq)]
pub enum BookLoad {
    Loaded(Book),
    Missing,
    /// 壊れている。空として扱い、ファイルは上書きしない
    Invalid,
}

/// ファイルがないときだけ Missing。読めない、UTF-8 でない、JSON として壊れているときは Invalid
pub fn load_book(path: &Path) -> BookLoad {
    match read_text(path) {
        ReadText::Missing => BookLoad::Missing,
        ReadText::Unreadable => BookLoad::Invalid,
        ReadText::Text(text) => match serde_json::from_str::<Book>(&text) {
            Ok(b) => BookLoad::Loaded(b),
            Err(_) => BookLoad::Invalid,
        },
    }
}
