//! 書き出しの集計。応答の記録から、期間ごとの金額の内訳、文脈の分布、会話とプロジェクトの一覧を作る

use crate::book::TokenCounts;
use crate::breakdown::{Role, LONG_CONTEXT_TOKENS};
use crate::candidates::desc_f64;
use crate::export::*;
use crate::export_evidence::{by_subagent_type, classify_writes, compaction_stats, flows, start_context, summarize_writes, CacheWrites, StartContext, SubagentTypeRow, WriteClass};
use crate::period::{last_days, within_days};
use crate::pricing::{price_for, PriceTable};
use crate::project::project_name;
use crate::record::{Compaction, UsageRecord};
use chrono::NaiveDate;
use std::collections::{BTreeMap, HashMap, HashSet};
use chrono::{DateTime, Utc};
use crate::view_prefs::PeriodKey;


/// 金額は小数2桁（セント）
pub fn round2(x: f64) -> f64 {
    (x * 100.0).round() / 100.0
}

/// 割合は小数3桁
pub fn round3(x: f64) -> f64 {
    (x * 1000.0).round() / 1000.0
}

fn ratio(part: f64, total: f64) -> f64 {
    if total > 0.0 {
        part / total
    } else {
        0.0
    }
}

/// "2026-09" の月の初日
pub fn month_first_day(month: &str) -> Option<NaiveDate> {
    let (y, m) = month.split_once('-')?;
    NaiveDate::from_ymd_opt(y.parse().ok()?, m.parse().ok()?, 1)
}

/// 応答1件の種類ごとの金額（pricing::cost_usd と同じ単価の選び方。単価のないモデルは None）
fn kind_cost(r: &UsageRecord, prices: &PriceTable) -> Option<[f64; 5]> {
    let p = price_for(r, prices)?;
    let per = |tokens: u64, price: f64| tokens as f64 * price / 1_000_000.0;
    Some([per(r.input, p.input), per(r.output, p.output), per(r.cache_write_5m, p.cache_write_5m), per(r.cache_write_1h, p.cache_write_1h), per(r.cache_read, p.cache_read)])
}

fn to_kind_usd(k: [f64; 5]) -> KindCostUsd {
    KindCostUsd { input: round2(k[0]), output: round2(k[1]), cache_write_5m: round2(k[2]), cache_write_1h: round2(k[3]), cache_read: round2(k[4]) }
}

/// 最近順位法。昇順に並べた v の p 番目（0〜1）の値
pub(crate) fn percentile(sorted: &[u64], p: f64) -> u64 {
    if sorted.is_empty() {
        return 0;
    }
    let rank = (p * sorted.len() as f64).ceil().max(1.0) as usize;
    sorted[rank.min(sorted.len()) - 1]
}

pub(crate) fn context_stats(v: &[u64]) -> ContextStats {
    if v.is_empty() {
        return ContextStats::default();
    }
    let mut s = v.to_vec();
    s.sort_unstable();
    let sum: u128 = s.iter().map(|x| *x as u128).sum();
    ContextStats {
        avg: (sum as f64 / s.len() as f64).round() as u64,
        p50: percentile(&s, 0.5),
        p90: percentile(&s, 0.9),
        max: *s.last().unwrap_or(&0),
    }
}

fn buckets(v: &[u64]) -> ContextBuckets {
    let n = v.len() as f64;
    let share = |f: &dyn Fn(u64) -> bool| round3(ratio(v.iter().filter(|x| f(**x)).count() as f64, n));
    ContextBuckets {
        lt_50k: share(&|x| x < 50_000),
        from_50k: share(&|x| (50_000..150_000).contains(&x)),
        from_150k: share(&|x| (150_000..400_000).contains(&x)),
        from_400k: share(&|x| x >= 400_000),
    }
}

/// 応答をまとめて数える入れ物
#[derive(Default)]
struct Agg {
    calls: u64,
    tokens: TokenCounts,
    /// 単価のあるモデルの金額の合計
    cost: f64,
    kinds: [f64; 5],
    sub_cost: f64,
    unpriced: bool,
    contexts: Vec<u64>,
}

impl Agg {
    fn add(&mut self, r: &UsageRecord, prices: &PriceTable) {
        self.calls += 1;
        self.tokens.add(r);
        self.contexts.push(r.input_side_tokens());
        match kind_cost(r, prices) {
            Some(k) => {
                for (a, b) in self.kinds.iter_mut().zip(k) {
                    *a += b;
                }
                let c: f64 = k.iter().sum();
                self.cost += c;
                if r.is_sidechain {
                    self.sub_cost += c;
                }
            }
            None => self.unpriced = true,
        }
    }

    fn context_p90(&self) -> u64 {
        context_stats(&self.contexts).p90
    }

    fn cache_hit_rate(&self) -> f64 {
        let t = &self.tokens;
        round3(ratio(t.cache_read as f64, (t.input + t.cache_write_5m + t.cache_write_1h + t.cache_read) as f64))
    }
}

/// 全体と、モデル×役割ごと
#[derive(Default)]
struct Group {
    total: Agg,
    roles: BTreeMap<(String, Role), Agg>,
}

impl Group {
    fn add(&mut self, r: &UsageRecord, prices: &PriceTable) {
        self.total.add(r, prices);
        self.roles.entry((r.model.clone(), Role::of(r))).or_default().add(r, prices);
    }

    /// 単価のあるモデルの金額の多い順。単価のないモデルはその後ろにトークン量の多い順
    fn sorted_roles(&self) -> Vec<(&(String, Role), &Agg)> {
        let mut v: Vec<_> = self.roles.iter().collect();
        v.sort_by(|a, b| {
            match (a.1.unpriced, b.1.unpriced) {
                (false, false) => desc_f64(a.1.cost, b.1.cost),
                (false, true) => std::cmp::Ordering::Less,
                (true, false) => std::cmp::Ordering::Greater,
                (true, true) => b.1.tokens.total().cmp(&a.1.tokens.total()),
            }
            .then_with(|| a.0.cmp(b.0))
        });
        v
    }
}

/// 会話ごとのプロジェクト。その会話の全応答のうち、応答が最も多い名前（会話の起動場所に近い名前）。
/// 会話の project も、プロジェクトの一覧の sessions も、この 1 つの規則で決める
pub struct SessionIndex {
    projects: HashMap<String, Option<String>>,
}

impl SessionIndex {
    pub fn new(records: &[&UsageRecord], roots: &[String]) -> Self {
        let mut names: HashMap<String, BTreeMap<String, u64>> = HashMap::new();
        for r in records {
            let Some(id) = r.session_id.as_deref() else { continue };
            let entry = names.entry(id.to_string()).or_default();
            if let Some(n) = project_name(r.cwd.as_deref(), roots) {
                *entry.entry(n).or_default() += 1;
            }
        }
        // 応答の最も多い名前。同数なら名前の昇順で先のもの
        let projects = names
            .into_iter()
            .map(|(id, m)| {
                let best = m.iter().max_by(|a, b| a.1.cmp(b.1).then_with(|| b.0.cmp(a.0))).map(|(n, _)| n.clone());
                (id, best)
            })
            .collect();
        Self { projects }
    }

    /// 会話のない応答は、その応答の作業ディレクトリから決める
    fn project_of(&self, r: &UsageRecord, roots: &[String]) -> Option<String> {
        match r.session_id.as_deref() {
            Some(id) => self.projects.get(id).cloned().flatten(),
            None => project_name(r.cwd.as_deref(), roots),
        }
    }
}

fn model_role(key: &(String, Role), a: &Agg) -> ExportModelRole {
    let c = context_stats(&a.contexts);
    ExportModelRole {
        model: key.0.clone(),
        role: key.1,
        api_calls: a.calls,
        tokens: a.tokens,
        cost_usd: to_kind_usd(a.kinds),
        unpriced: a.unpriced,
        context: RowContext { p50: c.p50, p90: c.p90, max: c.max },
    }
}

/// 金額の多い順、同額なら最後の応答の新しい順
fn by_cost_then_recent<T>(cost: impl Fn(&T) -> f64, last: impl Fn(&T) -> DateTime<Utc>) -> impl Fn(&T, &T) -> std::cmp::Ordering {
    move |a, b| desc_f64(cost(a), cost(b)).then_with(|| last(b).cmp(&last(a)))
}

pub struct WindowBuild {
    pub signals: Signals,
    pub window: ExportWindow,
    pub cache_writes: CacheWrites,
    pub by_subagent_type: Vec<SubagentTypeRow>,
    pub start_context: StartContext,
    pub by_model_role: Vec<ExportModelRole>,
    pub context: ExportContext,
    pub sessions: ExportList<ExportSession>,
    pub projects: ExportList<ExportProject>,
}

fn window_of(i: &ExportInput, key: PeriodKey, today: NaiveDate, log_start: Option<NaiveDate>) -> ExportWindow {
    let (from, _) = last_days(i.snap.generated_at, i.tz, key.days());
    ExportWindow {
        key,
        from,
        to: today,
        effective_from: log_start.map_or(from, |l| from.max(l)),
        truncated: log_start.is_some_and(|l| l > from),
    }
}

fn records_in<'a>(i: &'a ExportInput, days: i64) -> impl Iterator<Item = &'a UsageRecord> {
    let now = i.snap.generated_at;
    i.records.iter().copied().filter(move |r| within_days(r.timestamp, now, i.tz, days))
}

/// 詳細のない期間の合計だけ
pub fn other_windows(i: &ExportInput, today: NaiveDate, log_start: Option<NaiveDate>) -> Vec<OtherWindow> {
    OTHER_WINDOW_KEYS
        .into_iter()
        .map(|key| {
            let mut t = Agg::default();
            for r in records_in(i, key.days()) {
                t.add(r, i.prices);
            }
            OtherWindow {
                key,
                effective_from: window_of(i, key, today, log_start).effective_from,
                api_calls: t.calls,
                cost_usd: round2(t.cost),
                subagent_cost_share: round3(ratio(t.sub_cost, t.cost)),
                cache_hit_rate: t.cache_hit_rate(),
                context_p90: t.context_p90(),
            }
        })
        .collect()
}

/// 詳細を書き出す 1 期間（今日を含む暦日）
pub fn build_window(i: &ExportInput, idx: &SessionIndex, key: PeriodKey, today: NaiveDate, log_start: Option<NaiveDate>) -> WindowBuild {
    let mut all = Group::default();
    let mut by_session: HashMap<&str, (Group, DateTime<Utc>)> = HashMap::new();
    struct ProjAcc {
        calls: u64,
        cost: f64,
        sessions: HashSet<String>,
        last: DateTime<Utc>,
    }
    let mut by_project: BTreeMap<Option<String>, ProjAcc> = BTreeMap::new();
    for r in records_in(i, key.days()) {
        all.add(r, i.prices);
        if let Some(id) = r.session_id.as_deref() {
            let e = by_session.entry(id).or_insert_with(|| (Group::default(), r.timestamp));
            e.0.add(r, i.prices);
            e.1 = e.1.max(r.timestamp);
        }
        let p = by_project.entry(idx.project_of(r, i.roots)).or_insert_with(|| ProjAcc { calls: 0, cost: 0.0, sessions: HashSet::new(), last: r.timestamp });
        p.calls += 1;
        p.cost += kind_cost(r, i.prices).map_or(0.0, |k| k.iter().sum());
        if let Some(id) = r.session_id.as_deref() {
            p.sessions.insert(id.to_string());
        }
        p.last = p.last.max(r.timestamp);
    }
    let t = &all.total;
    let write_cost = t.kinds[2] + t.kinds[3];
    let n = t.contexts.len() as f64;
    let signals = Signals {
        cost_usd: round2(t.cost),
        has_unpriced: t.unpriced,
        cost_by_kind_usd: to_kind_usd(t.kinds),
        subagent_cost_share: round3(ratio(t.sub_cost, t.cost)),
        cache_hit_rate: t.cache_hit_rate(),
        cache_write_cost_share: round3(ratio(write_cost, t.cost)),
        context_p90: t.context_p90(),
        over_150k_response_share: round3(ratio(t.contexts.iter().filter(|x| **x > LONG_CONTEXT_TOKENS).count() as f64, n)),
    };

    // キャッシュ書き込みの原因と流れの開始時の文脈。流れは期間の外の応答もたどり、期間内の応答だけを数える
    let now = i.snap.generated_at;
    let in_window = |r: &UsageRecord| within_days(r.timestamp, now, i.tz, key.days());
    let flow_map = flows(i.records);
    let classified = classify_writes(&flow_map, i.compactions, i.prices, &in_window);
    let cache_writes = summarize_writes(&classified).rounded();
    let mut idle_by_session: HashMap<&str, f64> = HashMap::new();
    for c in classified.iter().filter(|c| c.class == WriteClass::IdleOverTtl) {
        if let Some(id) = c.rec.session_id.as_deref() {
            *idle_by_session.entry(id).or_default() += c.cost;
        }
    }
    let window_compactions: Vec<&Compaction> = i.compactions.iter().filter(|c| within_days(c.timestamp, now, i.tz, key.days())).collect();
    let mut compactions_by_session: HashMap<&str, u64> = HashMap::new();
    for c in &window_compactions {
        *compactions_by_session.entry(c.session_id.as_str()).or_default() += 1;
    }

    let by_model_role = all.sorted_roles().into_iter().map(|(k, a)| model_role(k, a)).collect();

    let mut sessions: Vec<(&str, Group, DateTime<Utc>)> = by_session.into_iter().map(|(id, (g, last))| (id, g, last)).collect();
    let order = by_cost_then_recent(|s: &(&str, Group, _)| s.1.total.cost, |s| s.2);
    sessions.sort_by(|a, b| order(a, b).then_with(|| a.0.cmp(b.0)));
    let session_count = sessions.len();
    let top_sessions = sessions
        .iter()
        .take(SESSION_ITEMS)
        .map(|(id, g, last)| ExportSession {
            id: id.to_string(),
            title: i.titles.get(*id).cloned(),
            project: idx.projects.get(*id).cloned().flatten(),
            last_at: *last,
            main_model: g.sorted_roles().into_iter().find(|(k, _)| k.1 == Role::Main).map(|(k, _)| k.0.clone()),
            api_calls: g.total.calls,
            cost_usd: round2(g.total.cost),
            subagent_cost_share: round3(ratio(g.total.sub_cost, g.total.cost)),
            context_max: context_stats(&g.total.contexts).max,
            output_tokens: g.total.tokens.output,
            compactions: compactions_by_session.get(*id).copied().unwrap_or(0),
            idle_rewrite_usd: round2(idle_by_session.get(*id).copied().unwrap_or(0.0)),
        })
        .collect();

    let mut projects: Vec<(Option<String>, ProjAcc)> = by_project.into_iter().collect();
    let order = by_cost_then_recent(|p: &(Option<String>, ProjAcc)| p.1.cost, |p| p.1.last);
    projects.sort_by(|a, b| order(a, b).then_with(|| a.0.cmp(&b.0)));
    let project_count = projects.len();
    let top_projects = projects
        .into_iter()
        .take(PROJECT_ITEMS)
        .map(|(name, p)| ExportProject { name, sessions: p.sessions.len(), api_calls: p.calls, cost_usd: round2(p.cost) })
        .collect();

    WindowBuild {
        signals,
        window: window_of(i, key, today, log_start),
        cache_writes,
        by_subagent_type: by_subagent_type(records_in(i, key.days()), i.prices),
        start_context: start_context(&flow_map, &in_window),
        by_model_role,
        context: ExportContext { buckets: buckets(&t.contexts), compactions: compaction_stats(&window_compactions) },
        sessions: ExportList { count: session_count, top: top_sessions },
        projects: ExportList { count: project_count, top: top_projects },
    }
}
