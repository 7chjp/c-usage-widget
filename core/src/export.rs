//! 統計の書き出し（schemaVersion 3）。機械が読む JSON（ExportDoc）を作る。
//! 画面用の Snapshot は軽いままにし、会話ごとの詳細などは書き出すときに応答の記録から計算する。
//! 同じ事実は 1 か所にだけ置く（モデル×役割は byModelRole、導出値は signals）。一覧は上位だけで、大きさは使用量によらず一定。
//! 金額は API 換算の見積もりで、このPC以外での利用は含まない。人が読む Markdown は export_md にある

use crate::book::{Book, TokenCounts};
use crate::breakdown::Role;
use crate::export_calc::{build_window, month_first_day, round2, SessionIndex};
use crate::export_evidence::{CacheWrites, CompactionStats, StartContext, SubagentTypeRow};
use crate::export_text::{texts, Notes};
use crate::monthly::{month_key, recent_months};
use crate::period::local_date;
use crate::pricing::{default_price_table, ModelPrice, PriceTable, PRICE_AS_OF};
use crate::record::{Compaction, UsageRecord};
use crate::snapshot::Snapshot;
use crate::stats_view::HISTORY_MONTHS;
use crate::view_prefs::PeriodKey;
use chrono::{DateTime, FixedOffset, NaiveDate, Utc};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};

pub const SCHEMA_VERSION: u32 = 3;
pub const APP_NAME: &str = "c-usage-widget";
/// 詳細を書き出す期間は 1 つだけ。ほかの期間は otherWindows に合計だけ
pub const WINDOW_KEY: PeriodKey = PeriodKey::D30;
pub const OTHER_WINDOW_KEYS: [PeriodKey; 2] = [PeriodKey::D7, PeriodKey::D90];
/// 会話の一覧とプロジェクトの一覧に載せる件数
pub const SESSION_ITEMS: usize = 10;
pub const PROJECT_ITEMS: usize = 10;

/// 米ドルでの種類ごとの金額
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KindCostUsd {
    pub input: f64,
    pub output: f64,
    pub cache_write_5m: f64,
    pub cache_write_1h: f64,
    pub cache_read: f64,
}

/// 応答ごとの入力側トークンの分布
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextStats {
    pub avg: u64,
    pub p50: u64,
    pub p90: u64,
    pub max: u64,
}

/// 応答数の割合。5万未満、5万以上15万未満、15万以上40万未満、40万以上
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct ContextBuckets {
    #[serde(rename = "lt50k")]
    pub lt_50k: f64,
    #[serde(rename = "50to150k")]
    pub from_50k: f64,
    #[serde(rename = "150to400k")]
    pub from_150k: f64,
    #[serde(rename = "gte400k")]
    pub from_400k: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportContext {
    pub buckets: ContextBuckets,
    /// 期間内の圧縮。1 件もなければ項目ごと省く
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compactions: Option<CompactionStats>,
}

/// モデル×役割の行。モデル×役割はこの配列にだけ現れる
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportModelRole {
    pub model: String,
    pub role: Role,
    pub api_calls: u64,
    pub tokens: TokenCounts,
    /// 種類ごとの金額。単価のないモデルは全部 0 で unpriced が真
    pub cost_usd: KindCostUsd,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unpriced: bool,
    pub context: RowContext,
}

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct RowContext {
    pub p50: u64,
    pub p90: u64,
    pub max: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportSession {
    pub id: String,
    pub title: Option<String>,
    pub project: Option<String>,
    pub last_at: DateTime<Utc>,
    /// 期間内のメインの応答で金額が最も多いモデル。メインの応答がなければ null
    pub main_model: Option<String>,
    pub api_calls: u64,
    pub cost_usd: f64,
    pub subagent_cost_share: f64,
    pub context_max: u64,
    pub output_tokens: u64,
    /// 期間内にこの会話で起きた圧縮の回数
    pub compactions: u64,
    /// この会話のキャッシュ書き込みのうち、cacheWrites.idleOverTtl に分けた金額（メインとサブの合計）
    pub idle_rewrite_usd: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportProject {
    /// cwd が分からない会話は null
    pub name: Option<String>,
    pub sessions: usize,
    pub api_calls: u64,
    pub cost_usd: f64,
}

/// 一覧。top は上位だけで、count が全件数
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ExportList<T> {
    pub count: usize,
    pub top: Vec<T>,
}

/// 導出値。ここに 1 か所だけ置き、計算式は notes.signals にある
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Signals {
    pub cost_usd: f64,
    /// 単価のないモデルの応答があり、その分は金額に入っていない
    pub has_unpriced: bool,
    pub cost_by_kind_usd: KindCostUsd,
    pub subagent_cost_share: f64,
    pub cache_hit_rate: f64,
    pub cache_write_cost_share: f64,
    pub context_p90: u64,
    /// 入力側が15万トークンを超えた応答の、応答数に占める割合
    pub over_150k_response_share: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportWindow {
    pub key: PeriodKey,
    /// 期間の初日と最終日（実行時の時差での暦日、両端を含む）
    pub from: NaiveDate,
    pub to: NaiveDate,
    /// max(from, scope.logStart)
    pub effective_from: NaiveDate,
    /// ログが期間の初日より後に始まっている
    pub truncated: bool,
}

/// 詳細のない期間の合計だけ
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OtherWindow {
    pub key: PeriodKey,
    pub effective_from: NaiveDate,
    pub api_calls: u64,
    pub cost_usd: f64,
    pub subagent_cost_share: f64,
    pub cache_hit_rate: f64,
    pub context_p90: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportScope {
    pub log_start: Option<NaiveDate>,
    pub log_end: Option<NaiveDate>,
    pub api_calls: u64,
    pub excluded: Vec<&'static str>,
    pub not_modeled: Vec<&'static str>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPlan {
    /// "Claude Pro" の形
    pub name: String,
    /// 月額（米ドル）。分からなければ null
    pub monthly_usd: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportPricing {
    pub as_of: &'static str,
    /// 書き出しの応答に現れるモデルの単価（100万トークンあたりの米ドル）
    pub usd_per_m_tok: BTreeMap<String, ModelPrice>,
    /// 既定の単価と違う値を設定で使っているモデル
    pub user_overridden: Vec<String>,
    /// 応答に現れたが単価がなく、金額に入っていないモデル
    pub unpriced_models: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportMonth {
    pub month: String,
    pub coverage_from: NaiveDate,
    pub in_progress: bool,
    pub cost_usd: f64,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub has_unpriced: bool,
}

/// キーの並びは 前提 → 答え → 根拠 → 推移
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportDoc {
    pub schema_version: u32,
    pub generated_at: DateTime<Utc>,
    pub app: String,
    /// 書き出したときの時差（"+09:00"）。期間の暦日はこの時差で決まる
    pub utc_offset: String,
    /// このファイルを渡された読み手への依頼
    pub how_to_use: &'static str,
    pub notes: Notes,
    pub scope: ExportScope,
    pub plan: Option<ExportPlan>,
    pub pricing: ExportPricing,
    pub signals: Signals,
    pub window: ExportWindow,
    pub cache_writes: CacheWrites,
    pub by_subagent_type: Vec<SubagentTypeRow>,
    pub start_context: StartContext,
    pub by_model_role: Vec<ExportModelRole>,
    pub context: ExportContext,
    pub sessions: ExportList<ExportSession>,
    pub projects: ExportList<ExportProject>,
    pub other_windows: Vec<OtherWindow>,
    /// 月ごとの API 換算額（今月を含む直近12か月のうち記録のある月）。節約額は持たず、読む側が max(0, costUsd - plan.monthlyUsd) で出す
    pub months: Vec<ExportMonth>,
}

/// 書き出しの入力。画面用の Snapshot に、書き出すときだけ必要な応答の記録を足したもの
pub struct ExportInput<'a> {
    pub snap: &'a Snapshot,
    pub records: &'a [&'a UsageRecord],
    /// 圧縮の境界
    pub compactions: &'a [Compaction],
    /// 会話の題名（sessionId → 題名）
    pub titles: &'a HashMap<String, String>,
    pub prices: &'a PriceTable,
    pub roots: &'a [String],
    /// 保存済みと突き合わせた後の月ごとの集計
    pub months: &'a Book,
    /// プランの月額（米ドル）。分からなければ None
    pub plan_monthly_usd: Option<f64>,
    pub tz: FixedOffset,
}

fn pricing(i: &ExportInput) -> ExportPricing {
    let defaults = default_price_table();
    let models: BTreeSet<&str> = i.records.iter().map(|r| r.model.as_str()).collect();
    let mut usd_per_m_tok = BTreeMap::new();
    let (mut user_overridden, mut unpriced_models) = (Vec::new(), Vec::new());
    for m in models {
        match i.prices.get(m) {
            Some(p) => {
                if defaults.get(m) != Some(p) {
                    user_overridden.push(m.to_string());
                }
                usd_per_m_tok.insert(m.to_string(), p.clone());
            }
            None => unpriced_models.push(m.to_string()),
        }
    }
    ExportPricing { as_of: PRICE_AS_OF, usd_per_m_tok, user_overridden, unpriced_models }
}

fn months(i: &ExportInput, today: NaiveDate) -> Vec<ExportMonth> {
    // 記録を見始めた日。これより前の月初は「記録がない」ので、coverageFrom は月初かこの日の遅いほう
    let observed = i.months.values().map(|e| local_date(e.coverage_start, i.tz)).min();
    let current = month_key(today);
    recent_months(i.months, i.snap.generated_at, i.tz, i.prices, HISTORY_MONTHS)
        .into_iter()
        .map(|r| {
            let first = month_first_day(&r.month).unwrap_or(today);
            ExportMonth {
                coverage_from: observed.map_or(first, |o| first.max(o)),
                in_progress: r.month == current,
                cost_usd: round2(r.cost_usd),
                has_unpriced: r.has_unpriced,
                month: r.month,
            }
        })
        .collect()
}

/// 書き出しの中身を作る。会話ごとの詳細は、画面の Snapshot ではなく応答の記録から計算する
pub fn build_export(i: &ExportInput) -> ExportDoc {
    let snap = i.snap;
    let now = snap.generated_at;
    let today = local_date(now, i.tz);
    let t = texts(snap.language);
    let log_start = snap.stats.log_start;
    let sessions = SessionIndex::new(i.records, i.roots);
    let w = build_window(i, &sessions, WINDOW_KEY, today, log_start);
    let plan = snap.plan.clone().map(|name| ExportPlan { name, monthly_usd: i.plan_monthly_usd.filter(|m| *m > 0.0) });
    ExportDoc {
        schema_version: SCHEMA_VERSION,
        generated_at: now,
        app: APP_NAME.to_string(),
        utc_offset: i.tz.to_string(),
        how_to_use: t.how_to_use,
        notes: Notes(t.notes.to_vec()),
        scope: ExportScope {
            log_start,
            log_end: i.records.iter().map(|r| local_date(r.timestamp, i.tz)).max(),
            api_calls: i.records.len() as u64,
            excluded: t.excluded.to_vec(),
            not_modeled: t.not_modeled.to_vec(),
        },
        plan,
        pricing: pricing(i),
        signals: w.signals,
        window: w.window,
        cache_writes: w.cache_writes,
        by_subagent_type: w.by_subagent_type,
        start_context: w.start_context,
        by_model_role: w.by_model_role,
        context: w.context,
        sessions: w.sessions,
        projects: w.projects,
        other_windows: crate::export_calc::other_windows(i, today, log_start),
        months: months(i, today),
    }
}

/// JSON にする。読み手のトークンを節約するため、字下げも改行もない圧縮形式
pub fn to_json(doc: &ExportDoc) -> serde_json::Result<String> {
    serde_json::to_string(doc)
}

/// 既定の書き出しのファイル名の語幹（"c-usage-widget-20260927"）
pub fn default_file_stem(now: DateTime<Utc>, tz: FixedOffset) -> String {
    format!("c-usage-widget-{}", now.with_timezone(&tz).format("%Y%m%d"))
}

#[cfg(test)]
#[path = "export_tests.rs"]
mod tests;
