use crate::book::TokenCounts;
use crate::cache::{cache_stats, CacheStats};
use crate::candidates::{desc_f64, top_union, CANDIDATES_PER_KEY};
use crate::period::within_days;
use crate::pricing::{cost_usd, PriceTable};
use crate::project::project_name;
use crate::record::UsageRecord;
use chrono::{DateTime, FixedOffset, Utc};
use serde::Serialize;
use std::cmp::Ordering;
use std::collections::BTreeMap;

/// 長い文脈とみなす、1回の応答の入力側トークンの下限（これを超えたものだけ）
pub const LONG_CONTEXT_TOKENS: u64 = 150_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Role {
    Main,
    Subagent,
}

impl Role {
    pub fn of(r: &UsageRecord) -> Self {
        if r.is_sidechain {
            Self::Subagent
        } else {
            Self::Main
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModelRoleRow {
    pub model: String,
    pub role: Role,
    pub turns: u64,
    pub tokens: u64,
    /// 単価表にないモデルは None
    pub cost_usd: Option<f64>,
    /// 単価のある行の換算額の合計に占める割合（0〜1）。単価のない行は None
    pub share: Option<f64>,
    /// 種類ごと（入力、出力、キャッシュ書き込み5分と1時間、キャッシュ読み出し）のトークン量
    pub kinds: TokenCounts,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct UsageMix {
    pub total_tokens: u64,
    pub subagent_tokens: u64,
    pub long_context_tokens: u64,
}

impl UsageMix {
    fn ratio(part: u64, total: u64) -> f64 {
        if total == 0 {
            0.0
        } else {
            part as f64 / total as f64
        }
    }

    pub fn subagent_share(&self) -> f64 {
        Self::ratio(self.subagent_tokens, self.total_tokens)
    }

    pub fn long_context_share(&self) -> f64 {
        Self::ratio(self.long_context_tokens, self.total_tokens)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ProjectRow {
    /// cwd がない応答は None（画面では「不明」）
    pub name: Option<String>,
    pub tokens: u64,
    pub cost_usd: f64,
    pub has_unpriced: bool,
    /// そのプロジェクトの期間内の最後の応答の時刻
    pub last_at: DateTime<Utc>,
    /// そのプロジェクトの期間内の応答のモデル×役割
    pub model_roles: Vec<ModelRoleRow>,
}

/// 期間の、モデル×役割、使い方の内訳、プロジェクト別
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RangeStats {
    /// 換算額の多い順。単価のない行はその後ろにトークン量の多い順
    pub model_roles: Vec<ModelRoleRow>,
    pub model_roles_unpriced: bool,
    pub mix: UsageMix,
    /// 期間の種類ごとのトークン量
    pub kinds: TokenCounts,
    /// 期間のキャッシュのヒット率と、浮いた金額
    pub cache: CacheStats,
    /// トークン量の多い順、換算額の多い順、最後の応答の新しい順のそれぞれ上位20件の和集合。トークン量の多い順に並べる
    pub projects: Vec<ProjectRow>,
}

#[derive(Default)]
struct Acc {
    turns: u64,
    tokens: u64,
    cost: f64,
    unpriced: bool,
    kinds: TokenCounts,
}

impl Acc {
    fn add(&mut self, r: &UsageRecord, prices: &PriceTable) {
        self.turns += 1;
        self.kinds.add(r);
        self.tokens += r.total_tokens();
        match cost_usd(r, prices) {
            Some(c) => self.cost += c,
            None => self.unpriced = true,
        }
    }
}

/// 渡した応答のモデル×役割の行。換算額の多い順、単価のない行はその後ろにトークン量の多い順。
/// 割合は単価のある行の換算額の合計に対する割合
pub fn model_role_rows<'a>(records: impl IntoIterator<Item = &'a UsageRecord>, prices: &PriceTable) -> Vec<ModelRoleRow> {
    let mut by_model_role: BTreeMap<(String, Role), Acc> = BTreeMap::new();
    for r in records {
        by_model_role.entry((r.model.clone(), Role::of(r))).or_default().add(r, prices);
    }
    let priced_total: f64 = by_model_role.values().filter(|a| !a.unpriced).map(|a| a.cost).sum();
    let mut rows: Vec<ModelRoleRow> = by_model_role
        .into_iter()
        .map(|((model, role), a)| {
            let cost_usd = (!a.unpriced).then_some(a.cost);
            let share = cost_usd.map(|c| if priced_total > 0.0 { c / priced_total } else { 0.0 });
            ModelRoleRow { model, role, turns: a.turns, tokens: a.tokens, cost_usd, share, kinds: a.kinds }
        })
        .collect();
    rows.sort_by(|a, b| {
        match (a.cost_usd, b.cost_usd) {
            (Some(x), Some(y)) => y.partial_cmp(&x).unwrap_or(Ordering::Equal),
            (Some(_), None) => Ordering::Less,
            (None, Some(_)) => Ordering::Greater,
            (None, None) => b.tokens.cmp(&a.tokens),
        }
        .then_with(|| a.model.cmp(&b.model))
        .then_with(|| a.role.cmp(&b.role))
    });
    rows
}

fn project_by_tokens(a: &ProjectRow, b: &ProjectRow) -> Ordering {
    b.tokens.cmp(&a.tokens).then_with(|| a.name.cmp(&b.name))
}

fn project_by_cost(a: &ProjectRow, b: &ProjectRow) -> Ordering {
    desc_f64(a.cost_usd, b.cost_usd).then_with(|| a.name.cmp(&b.name))
}

fn project_by_recent(a: &ProjectRow, b: &ProjectRow) -> Ordering {
    b.last_at.cmp(&a.last_at).then_with(|| a.name.cmp(&b.name))
}

/// 画面が出す件数 n に必要な分だけに絞る。並べ方ごとの上位 n 件の和集合で、入力の順のまま返す
pub fn trim_projects(rows: &[ProjectRow], n: usize) -> Vec<&ProjectRow> {
    top_union(rows.iter().collect(), n, &[&|a, b| project_by_tokens(a, b), &|a, b| project_by_cost(a, b), &|a, b| project_by_recent(a, b)])
}

/// 今日を含む days 暦日の、モデル×役割、使い方の内訳、プロジェクト別
pub fn range_stats<'a>(
    records: impl IntoIterator<Item = &'a UsageRecord>,
    now: DateTime<Utc>,
    tz: FixedOffset,
    prices: &PriceTable,
    roots: &[String],
    days: i64,
) -> RangeStats {
    let in_range: Vec<&UsageRecord> =
        records.into_iter().filter(|r| within_days(r.timestamp, now, tz, days)).collect();
    let mut by_project: BTreeMap<Option<String>, (Acc, Vec<&UsageRecord>)> = BTreeMap::new();
    let mut mix = UsageMix::default();
    let mut kinds = TokenCounts::default();
    for r in in_range.iter().copied() {
        kinds.add(r);
        let tokens = r.total_tokens();
        mix.total_tokens += tokens;
        if r.is_sidechain {
            mix.subagent_tokens += tokens;
        }
        if r.input_side_tokens() > LONG_CONTEXT_TOKENS {
            mix.long_context_tokens += tokens;
        }
        let (acc, recs) = by_project.entry(project_name(r.cwd.as_deref(), roots)).or_default();
        acc.add(r, prices);
        recs.push(r);
    }
    let model_roles = model_role_rows(in_range.iter().copied(), prices);
    let model_roles_unpriced = model_roles.iter().any(|m| m.cost_usd.is_none());
    let all: Vec<(ProjectRow, Vec<&UsageRecord>)> = by_project
        .into_iter()
        .map(|(name, (a, recs))| {
            let last_at = recs.iter().map(|r| r.timestamp).max().unwrap_or(now);
            (ProjectRow { name, tokens: a.tokens, cost_usd: a.cost, has_unpriced: a.unpriced, last_at, model_roles: Vec::new() }, recs)
        })
        .collect();
    type P<'r> = (ProjectRow, Vec<&'r UsageRecord>);
    let mut picked = top_union(all, CANDIDATES_PER_KEY, &[&|a: &P, b: &P| project_by_tokens(&a.0, &b.0), &|a: &P, b: &P| project_by_cost(&a.0, &b.0), &|a: &P, b: &P| project_by_recent(&a.0, &b.0)]);
    picked.sort_by(|a, b| project_by_tokens(&a.0, &b.0));
    // モデル×役割は候補に残ったプロジェクトだけ作る
    let projects = picked.into_iter().map(|(row, recs)| ProjectRow { model_roles: model_role_rows(recs, prices), ..row }).collect();
    let cache = cache_stats(in_range.iter().copied(), prices);
    RangeStats { model_roles, model_roles_unpriced, mix, kinds, cache, projects }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::default_price_table;
    use crate::project::default_project_roots;
    use crate::record::UsageRecord;
    use crate::test_support::record;
    use chrono::TimeZone;

    fn jst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    // 2026-09-27 12:00 JST
    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, 3, 0, 0).unwrap()
    }

    fn stats(recs: &[UsageRecord]) -> RangeStats {
        range_stats(recs, now(), jst(), &default_price_table(), &default_project_roots(), 7)
    }

    #[test]
    fn thirty_days_include_records_from_twenty_days_ago() {
        let old = now() - chrono::Duration::days(20);
        let recs = vec![
            UsageRecord { output: 5, ..record("a", "claude-opus-5", old) },
            UsageRecord { output: 7, ..record("b", "claude-opus-5", now()) },
        ];
        let week = range_stats(&recs, now(), jst(), &default_price_table(), &default_project_roots(), 7);
        let month = range_stats(&recs, now(), jst(), &default_price_table(), &default_project_roots(), 30);
        assert_eq!(week.mix.total_tokens, 7);
        assert_eq!(month.mix.total_tokens, 12);
        assert_eq!(month.model_roles[0].turns, 2);
    }

    #[test]
    fn model_role_rows_cover_every_record_given() {
        let recs = vec![
            UsageRecord { output: 1_000_000, ..record("a", "claude-sonnet-5", now()) },
            UsageRecord { output: 1_000_000, is_sidechain: true, ..record("b", "claude-sonnet-5", now()) },
            UsageRecord { output: 9, ..record("c", "claude-opus-9", now()) },
        ];
        let rows = model_role_rows(&recs, &default_price_table());
        assert_eq!(rows.len(), 3);
        assert_eq!(rows.iter().map(|r| r.tokens).sum::<u64>(), 2_000_009);
        assert_eq!(rows.last().map(|r| r.cost_usd), Some(None));
        let shares: f64 = rows.iter().filter_map(|r| r.share).sum();
        assert!((shares - 1.0).abs() < 1e-9);
    }

    #[test]
    fn token_kinds_add_up_per_row_and_period() {
        let recs = vec![
            UsageRecord { input: 1, output: 2, cache_write_5m: 3, cache_write_1h: 4, cache_read: 5, ..record("a", "claude-opus-5", now()) },
            UsageRecord { input: 10, cache_read: 50, ..record("b", "claude-opus-5", now()) },
            UsageRecord { output: 7, is_sidechain: true, ..record("c", "claude-sonnet-5", now()) },
        ];
        let s = stats(&recs);
        let k = TokenCounts { input: 11, output: 9, cache_write_5m: 3, cache_write_1h: 4, cache_read: 55 };
        assert_eq!(s.kinds, k);
        let main = s.model_roles.iter().find(|m| m.role == Role::Main).unwrap();
        assert_eq!(main.kinds, TokenCounts { output: 2, ..k });
        assert_eq!(main.kinds.total(), main.tokens);
        assert_eq!(s.model_roles.iter().map(|m| m.kinds.total()).sum::<u64>(), s.mix.total_tokens);
    }

    #[test]
    fn separates_roles_of_the_same_model() {
        let recs = vec![
            UsageRecord { output: 1_000_000, ..record("a", "claude-sonnet-5", now()) },
            UsageRecord { output: 3_000_000, is_sidechain: true, ..record("b", "claude-sonnet-5", now()) },
            UsageRecord { output: 1_000_000, is_sidechain: true, ..record("c", "claude-sonnet-5", now()) },
        ];
        let s = stats(&recs);
        assert_eq!(s.model_roles.len(), 2);
        let first = &s.model_roles[0];
        assert_eq!((first.model.as_str(), first.role, first.turns), ("claude-sonnet-5", Role::Subagent, 2));
        assert_eq!(first.tokens, 4_000_000);
        // Sonnet 5 の出力は $10/100万: サブエージェント $40、メイン $10
        assert!((first.cost_usd.unwrap() - 40.0).abs() < 1e-9);
        assert!((first.share.unwrap() - 0.8).abs() < 1e-9);
        assert_eq!(s.model_roles[1].role, Role::Main);
        assert!((s.model_roles[1].share.unwrap() - 0.2).abs() < 1e-9);
    }

    #[test]
    fn unpriced_rows_go_last_without_share() {
        let recs = vec![
            UsageRecord { output: 9_000_000, ..record("a", "claude-opus-9", now()) },
            UsageRecord { output: 1, ..record("b", "claude-sonnet-5", now()) },
        ];
        let s = stats(&recs);
        assert!(s.model_roles_unpriced);
        assert_eq!(s.model_roles[0].model, "claude-sonnet-5");
        assert_eq!(s.model_roles[0].share, Some(1.0));
        assert_eq!((s.model_roles[1].cost_usd, s.model_roles[1].share), (None, None));
    }

    #[test]
    fn long_context_counts_only_above_threshold() {
        let recs = vec![
            UsageRecord { cache_read: 149_990, input: 10, output: 100, ..record("a", "claude-opus-5", now()) },
            UsageRecord { cache_read: 149_990, input: 11, output: 100, ..record("b", "claude-opus-5", now()) },
        ];
        let s = stats(&recs);
        assert_eq!(s.mix.total_tokens, 150_100 + 150_101);
        assert_eq!(s.mix.long_context_tokens, 150_101);
    }

    #[test]
    fn subagent_share_is_by_tokens() {
        let recs = vec![
            UsageRecord { output: 300, ..record("a", "claude-opus-5", now()) },
            UsageRecord { output: 100, is_sidechain: true, ..record("b", "claude-sonnet-5", now()) },
        ];
        let s = stats(&recs);
        assert!((s.mix.subagent_share() - 0.25).abs() < 1e-9);
        assert_eq!(UsageMix::default().subagent_share(), 0.0);
    }

    #[test]
    fn projects_by_tokens_with_unknown() {
        let at = |id: &str, cwd: Option<&str>, out: u64| UsageRecord {
            output: out,
            cwd: cwd.map(str::to_string),
            ..record(id, "claude-sonnet-5", now())
        };
        let recs = vec![
            at("1", Some("/h/projects/alpha/src"), 50),
            at("2", Some("/h/projects/alpha"), 50),
            at("3", Some("/h/projects/beta"), 70),
            at("4", None, 60),
            at("5", Some("/h/misc/tool"), 10),
        ];
        let s = stats(&recs);
        let names: Vec<_> = s.projects.iter().map(|p| p.name.clone()).collect();
        assert_eq!(names, [Some("alpha".to_string()), Some("beta".to_string()), None, Some("misc/tool".to_string())]);
        assert_eq!(s.projects[0].tokens, 100);
        // プロジェクトごとのモデル×役割は、そのプロジェクトの応答だけから作る
        assert_eq!(s.projects[0].model_roles.iter().map(|m| m.tokens).sum::<u64>(), 100);
    }

    #[test]
    fn projects_union_keeps_old_but_expensive_and_recent_ones() {
        let day = |d: i64| now() - chrono::Duration::days(d);
        let at = |id: String, cwd: String, model: &str, out: u64, ts: DateTime<Utc>| UsageRecord {
            output: out,
            cwd: Some(cwd),
            ..record(&id, model, ts)
        };
        // トークン、金額、新しさがそろって並ぶプロジェクトが25件（big24 が最も多く、高く、新しい）
        let mut recs: Vec<UsageRecord> = (0..25)
            .map(|i| at(format!("b{i}"), format!("/h/projects/big{i:02}"), "claude-sonnet-5", 1_000 + i as u64, day(84 - i)))
            .collect();
        // トークンは少ないが最も高い古いもの（Opus 5 の出力は Sonnet 5 の2.5倍）、トークンも金額も少ないが最も新しいもの
        recs.push(at("e".into(), "/h/projects/expensive".into(), "claude-opus-5", 1_000, day(85)));
        recs.push(at("n".into(), "/h/projects/newest".into(), "claude-opus-9", 1, now()));
        let s = range_stats(&recs, now(), jst(), &default_price_table(), &default_project_roots(), 90);
        let names: Vec<String> = s.projects.iter().filter_map(|p| p.name.clone()).collect();
        assert_eq!(s.projects.len(), 22);
        assert!(names.contains(&"expensive".to_string()));
        assert!(names.contains(&"newest".to_string()));
        assert!(!names.contains(&"big00".to_string()));
        let newest = s.projects.iter().find(|p| p.name.as_deref() == Some("newest")).unwrap();
        assert_eq!(newest.last_at, now());
        // トークン量の多い順に並ぶ
        assert!(s.projects.windows(2).all(|w| w[0].tokens >= w[1].tokens));
    }

    #[test]
    fn ignores_records_older_than_seven_days() {
        let old = Utc.with_ymd_and_hms(2026, 9, 20, 14, 59, 59).unwrap();
        let s = stats(&[UsageRecord { output: 5, ..record("a", "claude-opus-5", old) }]);
        assert_eq!(s, RangeStats::default());
    }
}
