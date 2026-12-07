//! 書き出しの根拠の集計。キャッシュ書き込みの原因、サブエージェントの種類ごとの行、流れの開始時の文脈、圧縮。
//! 流れ = メインは sessionId、サブエージェントは agentId ごとの応答の時刻順。すべて純粋な関数

use crate::export_calc::{percentile, round2, round3};
use crate::pricing::{price_for, PriceTable};
use crate::record::{Compaction, UsageRecord};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::HashMap;

/// 空きによる再書き込みとみなす条件。書き込みの TTL（1 時間の書き込みは 3600 秒、5 分は 300 秒）を間隔が超え、
/// 書き込みが前の応答の入力側の半分を超え、かつ 20,000 トークンを超える
const TTL_1H_SECS: i64 = 3600;
const TTL_5M_SECS: i64 = 300;
const IDLE_MIN_SHARE: f64 = 0.5;
const IDLE_MIN_TOKENS: u64 = 20_000;
/// bySubagentType の最大の行数（超えた分は 1 行 other にまとめる。other を含む）
pub const SUBAGENT_ROWS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum WriteClass {
    AfterCompact,
    ModelSwitch,
    IdleOverTtl,
    StreamStart,
    Incremental,
}

/// 流れの時刻順の応答。流れの鍵は、メインが sessionId、サブエージェントが agentId（なければ sessionId）
pub fn flows<'a>(all: &[&'a UsageRecord]) -> HashMap<String, Vec<&'a UsageRecord>> {
    let mut m: HashMap<String, Vec<&'a UsageRecord>> = HashMap::new();
    for r in all {
        m.entry(flow_key(r)).or_default().push(r);
    }
    for v in m.values_mut() {
        v.sort_by(|a, b| a.timestamp.cmp(&b.timestamp).then_with(|| a.id.cmp(&b.id)));
    }
    m
}

pub fn flow_key(r: &UsageRecord) -> String {
    if r.is_sidechain {
        format!("s:{}", r.agent_id.as_deref().or(r.session_id.as_deref()).unwrap_or(""))
    } else {
        format!("m:{}", r.session_id.as_deref().unwrap_or(""))
    }
}

/// 応答 1 件の書き込みの原因。優先順位は afterCompact、modelSwitch、idleOverTtl、streamStart、incremental
pub fn classify(prev: Option<&UsageRecord>, cur: &UsageRecord, compacted_between: bool) -> WriteClass {
    let Some(prev) = prev else { return WriteClass::StreamStart };
    if compacted_between {
        return WriteClass::AfterCompact;
    }
    if prev.model != cur.model {
        return WriteClass::ModelSwitch;
    }
    let write = cur.cache_write_5m + cur.cache_write_1h;
    let ttl = if cur.cache_write_1h >= cur.cache_write_5m { TTL_1H_SECS } else { TTL_5M_SECS };
    let gap = (cur.timestamp - prev.timestamp).num_seconds();
    if gap > ttl && write > IDLE_MIN_TOKENS && write as f64 > IDLE_MIN_SHARE * prev.input_side_tokens() as f64 {
        return WriteClass::IdleOverTtl;
    }
    WriteClass::Incremental
}

pub struct Classified<'a> {
    pub rec: &'a UsageRecord,
    pub class: WriteClass,
    pub tokens: u64,
    pub cost: f64,
}

/// 期間内で書き込みのある応答を、原因ごとに分ける。圧縮はメインの流れにだけ効く
pub fn classify_writes<'a>(
    flows: &HashMap<String, Vec<&'a UsageRecord>>,
    compactions: &[Compaction],
    prices: &PriceTable,
    in_window: &dyn Fn(&UsageRecord) -> bool,
) -> Vec<Classified<'a>> {
    let mut by_session: HashMap<&str, Vec<DateTime<Utc>>> = HashMap::new();
    for c in compactions.iter().filter(|c| !c.is_sidechain) {
        by_session.entry(c.session_id.as_str()).or_default().push(c.timestamp);
    }
    for v in by_session.values_mut() {
        v.sort();
    }
    let mut out = Vec::new();
    for seq in flows.values() {
        for (idx, r) in seq.iter().enumerate() {
            let tokens = r.cache_write_5m + r.cache_write_1h;
            if tokens == 0 || !in_window(r) {
                continue;
            }
            let prev = if idx == 0 { None } else { Some(seq[idx - 1]) };
            let compacted = match (prev, r.session_id.as_deref()) {
                (Some(p), Some(sid)) if !r.is_sidechain => by_session.get(sid).is_some_and(|v| {
                    // 前の応答より後、この応答以前に境界がある
                    v.partition_point(|t| *t <= r.timestamp) > v.partition_point(|t| *t <= p.timestamp)
                }),
                _ => false,
            };
            let class = classify(prev, r, compacted);
            let cost = price_for(r, prices).map_or(0.0, |p| {
                (r.cache_write_5m as f64 * p.cache_write_5m + r.cache_write_1h as f64 * p.cache_write_1h) / 1_000_000.0
            });
            out.push(Classified { rec: r, class, tokens, cost });
        }
    }
    out
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClassTotal {
    pub n: u64,
    pub tokens: u64,
    pub cost_usd: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct RoleSplit {
    pub main: ClassTotal,
    pub subagent: ClassTotal,
}

/// キャッシュ書き込みの金額を、原因 1 つずつに分けたもの。全部足すと signals.costByKindUsd の書き込み 2 種の合計になる
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheWrites {
    pub idle_over_ttl: RoleSplit,
    pub stream_start: RoleSplit,
    pub model_switch: RoleSplit,
    pub after_compact: RoleSplit,
    pub incremental_usd: f64,
}

impl CacheWrites {
    /// 書き出し用に金額を小数 2 桁へ丸める
    pub fn rounded(mut self) -> Self {
        for s in [&mut self.idle_over_ttl, &mut self.stream_start, &mut self.model_switch, &mut self.after_compact] {
            s.main.cost_usd = round2(s.main.cost_usd);
            s.subagent.cost_usd = round2(s.subagent.cost_usd);
        }
        self.incremental_usd = round2(self.incremental_usd);
        self
    }

    /// 丸める前の全原因の合計
    pub fn total_usd(&self) -> f64 {
        [self.idle_over_ttl, self.stream_start, self.model_switch, self.after_compact].iter().map(|s| s.main.cost_usd + s.subagent.cost_usd).sum::<f64>() + self.incremental_usd
    }
}

pub fn summarize_writes(items: &[Classified]) -> CacheWrites {
    let mut w = CacheWrites::default();
    for c in items {
        let split = match c.class {
            WriteClass::Incremental => {
                w.incremental_usd += c.cost;
                continue;
            }
            WriteClass::IdleOverTtl => &mut w.idle_over_ttl,
            WriteClass::StreamStart => &mut w.stream_start,
            WriteClass::ModelSwitch => &mut w.model_switch,
            WriteClass::AfterCompact => &mut w.after_compact,
        };
        let t = if c.rec.is_sidechain { &mut split.subagent } else { &mut split.main };
        t.n += 1;
        t.tokens += c.tokens;
        t.cost_usd += c.cost;
    }
    w
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct CallsPerSpawn {
    pub p50: u64,
    pub p90: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SubagentTypeRow {
    pub agent_type: String,
    pub model: String,
    pub spawns: u64,
    pub api_calls: u64,
    pub cost_usd: f64,
    pub output_tokens: u64,
    pub calls_per_spawn: CallsPerSpawn,
    pub cost_per_spawn_p50: f64,
}

/// 種類×モデルの集計中の値。spawn（agentId）ごとの応答数と金額を持つ
#[derive(Default)]
struct TypeAcc {
    spawns: HashMap<String, (u64, f64)>,
    output: u64,
}

impl TypeAcc {
    fn cost(&self) -> f64 {
        self.spawns.values().map(|s| s.1).sum()
    }

    fn merge(&mut self, o: TypeAcc) {
        for (k, (n, c)) in o.spawns {
            let e = self.spawns.entry(k).or_default();
            e.0 += n;
            e.1 += c;
        }
        self.output += o.output;
    }

    fn row(&self, agent_type: &str, model: &str) -> SubagentTypeRow {
        let mut calls: Vec<u64> = self.spawns.values().map(|s| s.0).collect();
        calls.sort_unstable();
        let mut costs: Vec<f64> = self.spawns.values().map(|s| s.1).collect();
        costs.sort_by(f64::total_cmp);
        let cost_p50 = if costs.is_empty() { 0.0 } else { costs[((0.5 * costs.len() as f64).ceil().max(1.0) as usize).min(costs.len()) - 1] };
        SubagentTypeRow {
            agent_type: agent_type.to_string(),
            model: model.to_string(),
            spawns: self.spawns.len() as u64,
            api_calls: calls.iter().sum(),
            cost_usd: round2(self.cost()),
            output_tokens: self.output,
            calls_per_spawn: CallsPerSpawn { p50: percentile(&calls, 0.5), p90: percentile(&calls, 0.9) },
            cost_per_spawn_p50: round3(cost_p50),
        }
    }
}

/// サブエージェントの応答（期間内）を種類×モデルで分ける。金額の多い順で SUBAGENT_ROWS 行まで、超えた分は other 1 行
pub fn by_subagent_type<'a>(records: impl Iterator<Item = &'a UsageRecord>, prices: &PriceTable) -> Vec<SubagentTypeRow> {
    let mut map: HashMap<(String, String), TypeAcc> = HashMap::new();
    for r in records.filter(|r| r.is_sidechain) {
        let kind = r.agent_type.clone().unwrap_or_else(|| "unknown".to_string());
        let acc = map.entry((kind, r.model.clone())).or_default();
        let spawn = r.agent_id.clone().unwrap_or_else(|| format!("~{}", r.session_id.as_deref().unwrap_or("")));
        let e = acc.spawns.entry(spawn).or_default();
        e.0 += 1;
        e.1 += crate::pricing::cost_usd(r, prices).unwrap_or(0.0);
        acc.output += r.output;
    }
    let mut v: Vec<((String, String), TypeAcc)> = map.into_iter().collect();
    v.sort_by(|a, b| b.1.cost().total_cmp(&a.1.cost()).then_with(|| a.0.cmp(&b.0)));
    if v.len() <= SUBAGENT_ROWS {
        return v.iter().map(|(k, a)| a.row(&k.0, &k.1)).collect();
    }
    let rest = v.split_off(SUBAGENT_ROWS - 1);
    let mut other = TypeAcc::default();
    for (_, a) in rest {
        other.merge(a);
    }
    let mut rows: Vec<SubagentTypeRow> = v.iter().map(|(k, a)| a.row(&k.0, &k.1)).collect();
    rows.push(other.row("other", "other"));
    rows
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartContextStats {
    pub p50: u64,
    pub p90: u64,
    pub cache_read_share: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct StartContext {
    pub main: StartContextStats,
    pub subagent: StartContextStats,
}

/// 流れの最初の応答（期間内のもの）の入力側トークン。サブエージェントでは、開始時に引き継ぐ文脈の大きさの目安
pub fn start_context(flows: &HashMap<String, Vec<&UsageRecord>>, in_window: &dyn Fn(&UsageRecord) -> bool) -> StartContext {
    let stats = |sidechain: bool| {
        let firsts: Vec<&UsageRecord> = flows.values().filter_map(|v| v.first().copied()).filter(|r| r.is_sidechain == sidechain && in_window(r)).collect();
        let mut sizes: Vec<u64> = firsts.iter().map(|r| r.input_side_tokens()).collect();
        sizes.sort_unstable();
        let total: u64 = sizes.iter().sum();
        let read: u64 = firsts.iter().map(|r| r.cache_read).sum();
        StartContextStats {
            p50: percentile(&sizes, 0.5),
            p90: percentile(&sizes, 0.9),
            cache_read_share: if total > 0 { round3(read as f64 / total as f64) } else { 0.0 },
        }
    };
    StartContext { main: stats(false), subagent: stats(true) }
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct PreTokens {
    pub p50: u64,
    pub max: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CompactionStats {
    pub count: u64,
    pub auto: u64,
    pub manual: u64,
    pub pre_tokens: PreTokens,
}

/// 圧縮の件数と直前の大きさ。1 件もなければ None（書き出しでは項目ごと省く）
pub fn compaction_stats(items: &[&Compaction]) -> Option<CompactionStats> {
    if items.is_empty() {
        return None;
    }
    let mut pre: Vec<u64> = items.iter().map(|c| c.pre_tokens).collect();
    pre.sort_unstable();
    Some(CompactionStats {
        count: items.len() as u64,
        auto: items.iter().filter(|c| c.trigger == "auto").count() as u64,
        manual: items.iter().filter(|c| c.trigger == "manual").count() as u64,
        pre_tokens: PreTokens { p50: percentile(&pre, 0.5), max: *pre.last().unwrap_or(&0) },
    })
}

#[cfg(test)]
#[path = "export_evidence_tests.rs"]
mod tests;
