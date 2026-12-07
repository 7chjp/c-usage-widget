use crate::breakdown::{model_role_rows, ModelRoleRow};
use crate::candidates::{desc_f64, top_union};
use crate::period::within_days;
use crate::pricing::{cost_usd, PriceTable};
use crate::record::UsageRecord;
use chrono::{DateTime, FixedOffset, Utc};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap};

#[derive(Debug, Clone, PartialEq)]
pub struct SessionRow {
    pub session_id: String,
    /// メインとサブエージェントを合わせた最初の応答の時刻
    pub started_at: DateTime<Utc>,
    pub last_at: DateTime<Utc>,
    /// 指揮役。メインの応答がなければ None
    pub lead_model: Option<String>,
    pub cost_usd: f64,
    pub has_unpriced: bool,
    /// トークン量に占めるサブエージェントの割合（0〜1）
    pub subagent_share: f64,
    pub turns: u64,
    /// この会話のログに残る全応答のトークン量
    pub tokens: u64,
    /// この会話のログに残る全応答のモデル×役割（期間で切らない）
    pub model_roles: Vec<ModelRoleRow>,
    /// 会話の題名。集計の後で stats::with_titles が入れる
    pub title: Option<String>,
}

#[derive(Default)]
struct ModelAcc {
    tokens: u64,
    cost: f64,
    priced: bool,
}

pub(crate) struct SessionAcc {
    pub(crate) started_at: DateTime<Utc>,
    pub(crate) last_at: DateTime<Utc>,
    main_models: BTreeMap<String, ModelAcc>,
    pub(crate) cost: f64,
    pub(crate) unpriced: bool,
    pub(crate) tokens: u64,
    pub(crate) subagent_tokens: u64,
    pub(crate) turns: u64,
}

impl SessionAcc {
    pub(crate) fn new(ts: DateTime<Utc>) -> Self {
        Self {
            started_at: ts,
            last_at: ts,
            main_models: BTreeMap::new(),
            cost: 0.0,
            unpriced: false,
            tokens: 0,
            subagent_tokens: 0,
            turns: 0,
        }
    }

    pub(crate) fn add(&mut self, r: &UsageRecord, prices: &PriceTable) {
        self.started_at = self.started_at.min(r.timestamp);
        self.last_at = self.last_at.max(r.timestamp);
        let tokens = r.total_tokens();
        let cost = cost_usd(r, prices);
        self.turns += 1;
        self.tokens += tokens;
        match cost {
            Some(c) => self.cost += c,
            None => self.unpriced = true,
        }
        if r.is_sidechain {
            self.subagent_tokens += tokens;
        } else {
            let m = self.main_models.entry(r.model.clone()).or_default();
            m.tokens += tokens;
            if let Some(c) = cost {
                m.cost += c;
                m.priced = true;
            }
        }
    }

    /// メインの応答で換算額が最も多いモデル。単価のあるモデルがなければトークン量が最も多いモデル
    pub(crate) fn lead(&self) -> Option<String> {
        let priced = self
            .main_models
            .iter()
            .filter(|(_, m)| m.priced)
            .max_by(|a, b| a.1.cost.partial_cmp(&b.1.cost).unwrap_or(Ordering::Equal).then_with(|| b.0.cmp(a.0)));
        let chosen = priced.or_else(|| {
            self.main_models.iter().max_by(|a, b| a.1.tokens.cmp(&b.1.tokens).then_with(|| b.0.cmp(a.0)))
        });
        chosen.map(|(name, _)| name.clone())
    }
}

fn by_recent(a: &SessionRow, b: &SessionRow) -> Ordering {
    b.last_at.cmp(&a.last_at).then_with(|| a.session_id.cmp(&b.session_id))
}

fn by_cost(a: &SessionRow, b: &SessionRow) -> Ordering {
    desc_f64(a.cost_usd, b.cost_usd).then_with(|| by_recent(a, b))
}

fn by_tokens(a: &SessionRow, b: &SessionRow) -> Ordering {
    b.tokens.cmp(&a.tokens).then_with(|| by_recent(a, b))
}

fn by_sub(a: &SessionRow, b: &SessionRow) -> Ordering {
    desc_f64(a.subagent_share, b.subagent_share).then_with(|| by_recent(a, b))
}

/// 画面が出す件数 n に必要な分だけに絞る。並べ方ごとの上位 n 件の和集合で、入力の順のまま返す
pub fn trim_to_limit(rows: &[SessionRow], n: usize) -> Vec<&SessionRow> {
    top_union(rows.iter().collect(), n, &[&|a, b| by_recent(a, b), &|a, b| by_cost(a, b), &|a, b| by_tokens(a, b), &|a, b| by_sub(a, b)])
}

/// 期間ごと（今日を含む days 暦日）の会話の候補。期間内に応答がある会話のうち、最後の応答の新しい順、
/// 換算額の多い順、トークン量の多い順、サブエージェントの割合の多い順のそれぞれ上位 per_key 件の和集合を、最後の応答の新しい順に返す。
/// 値は期間で切らず、ログに残る全応答で計算する。ログは期間の数によらず1度だけたどる
pub fn session_candidates(
    records: &[&UsageRecord],
    now: DateTime<Utc>,
    tz: FixedOffset,
    prices: &PriceTable,
    periods_days: &[i64],
    per_key: usize,
) -> Vec<Vec<SessionRow>> {
    let mut by_session: BTreeMap<&str, (SessionAcc, Vec<&UsageRecord>)> = BTreeMap::new();
    for r in records.iter().copied() {
        let Some(id) = r.session_id.as_deref() else { continue };
        let (acc, mine) = by_session.entry(id).or_insert_with(|| (SessionAcc::new(r.timestamp), Vec::new()));
        acc.add(r, prices);
        mine.push(r);
    }
    let rows: Vec<SessionRow> = by_session
        .iter()
        .map(|(id, (a, _))| SessionRow {
            session_id: id.to_string(),
            started_at: a.started_at,
            last_at: a.last_at,
            lead_model: a.lead(),
            cost_usd: a.cost,
            has_unpriced: a.unpriced,
            subagent_share: if a.tokens == 0 { 0.0 } else { a.subagent_tokens as f64 / a.tokens as f64 },
            turns: a.turns,
            tokens: a.tokens,
            model_roles: Vec::new(),
            title: None,
        })
        .collect();
    // モデル×役割は候補に入った会話だけ、期間をまたいで1度だけ計算する
    let mut roles: HashMap<String, Vec<ModelRoleRow>> = HashMap::new();
    periods_days
        .iter()
        .map(|&days| {
            let in_period: Vec<SessionRow> = rows.iter().filter(|r| within_days(r.last_at, now, tz, days)).cloned().collect();
            let mut picked = top_union(in_period, per_key, &[&by_recent, &by_cost, &by_tokens, &by_sub]);
            picked.sort_by(by_recent);
            picked
                .into_iter()
                .map(|row| {
                    let model_roles = roles
                        .entry(row.session_id.clone())
                        .or_insert_with(|| {
                            let mine = by_session.get(row.session_id.as_str()).map(|(_, m)| m.as_slice()).unwrap_or_default();
                            model_role_rows(mine.iter().copied(), prices)
                        })
                        .clone();
                    SessionRow { model_roles, ..row }
                })
                .collect()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pricing::default_price_table;
    use crate::test_support::record;
    use chrono::{Duration, TimeZone};

    fn jst() -> FixedOffset {
        FixedOffset::east_opt(9 * 3600).unwrap()
    }

    // 2026-09-27 12:00 JST
    fn now() -> DateTime<Utc> {
        Utc.with_ymd_and_hms(2026, 9, 27, 3, 0, 0).unwrap()
    }

    fn rec(id: &str, session: &str, model: &str, ts: DateTime<Utc>, output: u64, sidechain: bool) -> UsageRecord {
        UsageRecord {
            output,
            is_sidechain: sidechain,
            session_id: Some(session.into()),
            ..record(id, model, ts)
        }
    }

    fn sessions_in(recs: &[UsageRecord], days: i64) -> Vec<SessionRow> {
        let refs: Vec<&UsageRecord> = recs.iter().collect();
        session_candidates(&refs, now(), jst(), &default_price_table(), &[days], 5).remove(0)
    }

    fn sessions(recs: &[UsageRecord]) -> Vec<SessionRow> {
        sessions_in(recs, 7)
    }

    #[test]
    fn candidates_include_top_subagent_share_even_when_otherwise_low() {
        // 5件ずつ選ぶので、新しさ、金額、トークンでは6番目になる会話も、サブエージェントの割合が最大なら入る
        let mut recs: Vec<UsageRecord> = (0..5)
            .map(|i| rec(&format!("m{i}"), &format!("main{i}"), "claude-sonnet-5", now() - Duration::minutes(i), 1000, false))
            .collect();
        recs.push(rec("s", "mostly-sub", "claude-sonnet-5", now() - Duration::hours(5), 1, true));
        let ids = sessions(&recs).into_iter().map(|s| s.session_id).collect::<Vec<_>>();
        assert_eq!(ids.len(), 6);
        assert!(ids.contains(&"mostly-sub".to_string()));
    }

    #[test]
    fn trimming_to_the_shown_count_keeps_the_top_of_every_sort_key() {
        // 件数1。新しさの1位は new、金額とトークンの1位は big、サブの割合の1位は sub。mid はどれでも2位以下なので落ちる
        let recs = vec![
            rec("1", "new", "claude-sonnet-5", now() - Duration::minutes(1), 10, false),
            rec("2", "big", "claude-sonnet-5", now() - Duration::hours(2), 9_000_000, false),
            rec("3", "sub", "claude-sonnet-5", now() - Duration::hours(3), 5, true),
            rec("4", "mid", "claude-sonnet-5", now() - Duration::hours(4), 1_000, false),
        ];
        let all = sessions(&recs);
        assert_eq!(all.len(), 4);
        let ids = trim_to_limit(&all, 1).into_iter().map(|s| s.session_id.as_str()).collect::<Vec<_>>();
        assert_eq!(ids, ["new", "big", "sub"]);
    }

    #[test]
    fn longer_period_adds_older_sessions_as_candidates() {
        let recs = vec![
            rec("1", "recent", "claude-sonnet-5", now() - Duration::hours(1), 1, false),
            rec("2", "older", "claude-sonnet-5", now() - Duration::days(10), 1, false),
            rec("3", "oldest", "claude-sonnet-5", now() - Duration::days(40), 1, false),
        ];
        let ids = |days| sessions_in(&recs, days).into_iter().map(|s| s.session_id).collect::<Vec<_>>();
        assert_eq!(ids(7), ["recent"]);
        assert_eq!(ids(30), ["recent", "older"]);
        assert_eq!(ids(90), ["recent", "older", "oldest"]);
    }

    #[test]
    fn session_model_roles_add_up_to_the_session() {
        let t = now() - Duration::hours(1);
        let recs = vec![
            rec("1", "s1", "claude-opus-5", t, 1_000_000, false),
            rec("2", "s1", "claude-sonnet-5", t, 2_000_000, true),
            rec("3", "s1", "claude-sonnet-5", t, 3_000_000, true),
            // 別の会話の応答は入らない
            rec("4", "s2", "claude-opus-5", t, 9_000_000, false),
        ];
        let s = sessions(&recs);
        let s1 = s.iter().find(|x| x.session_id == "s1").unwrap();
        assert_eq!(s1.model_roles.len(), 2);
        let tokens: u64 = s1.model_roles.iter().map(|m| m.tokens).sum();
        assert_eq!(tokens, 6_000_000);
        let cost: f64 = s1.model_roles.iter().filter_map(|m| m.cost_usd).sum();
        assert!((cost - s1.cost_usd).abs() < 1e-9);
        assert_eq!(s1.model_roles.iter().map(|m| m.turns).sum::<u64>(), s1.turns);
    }

    #[test]
    fn session_model_roles_use_responses_outside_the_period() {
        let recs = vec![
            rec("1", "s1", "claude-opus-5", now() - Duration::days(9), 4, false),
            rec("2", "s1", "claude-opus-5", now(), 1, false),
        ];
        let s = sessions(&recs);
        assert_eq!(s[0].model_roles[0].tokens, 5);
    }

    #[test]
    fn merges_main_and_subagent_and_picks_costliest_main_model() {
        let t = now() - Duration::hours(1);
        let recs = vec![
            // メイン: Opus 5 の出力 $25/100万、Sonnet 5 は $10/100万
            rec("1", "s1", "claude-opus-5", t, 1_000_000, false),
            rec("2", "s1", "claude-sonnet-5", t, 2_000_000, false),
            // サブエージェントの Sonnet は指揮役の判定に入らない
            rec("3", "s1", "claude-sonnet-5", t - Duration::minutes(5), 5_000_000, true),
        ];
        let s = sessions(&recs);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].lead_model.as_deref(), Some("claude-opus-5"));
        assert_eq!(s[0].turns, 3);
        assert_eq!(s[0].started_at, t - Duration::minutes(5));
        assert!((s[0].cost_usd - (25.0 + 20.0 + 50.0)).abs() < 1e-9);
        assert!((s[0].subagent_share - 5.0 / 8.0).abs() < 1e-9);
    }

    #[test]
    fn lead_falls_back_to_most_tokens_when_main_is_unpriced() {
        let recs = vec![
            rec("1", "s1", "claude-opus-9", now(), 10, false),
            rec("2", "s1", "claude-next-1", now(), 30, false),
            rec("3", "s1", "claude-sonnet-5", now(), 99, true),
        ];
        let s = sessions(&recs);
        assert_eq!(s[0].lead_model.as_deref(), Some("claude-next-1"));
        assert!(s[0].has_unpriced);
    }

    #[test]
    fn period_selects_sessions_but_totals_use_all_responses() {
        let eight_days_ago = now() - Duration::days(8);
        let recs = vec![
            rec("1", "old-only", "claude-sonnet-5", eight_days_ago, 5, false),
            rec("2", "spanning", "claude-sonnet-5", eight_days_ago, 7, false),
            rec("3", "spanning", "claude-sonnet-5", now(), 1, false),
        ];
        let s = sessions(&recs);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].session_id, "spanning");
        assert_eq!(s[0].turns, 2);
        assert_eq!(s[0].started_at, eight_days_ago);
    }

    #[test]
    fn newest_first_and_limited() {
        let recs: Vec<UsageRecord> = (0..7)
            .map(|i| rec(&format!("m{i}"), &format!("s{i}"), "claude-sonnet-5", now() - Duration::hours(i), 1, false))
            .collect();
        let ids: Vec<_> = sessions(&recs).into_iter().map(|s| s.session_id).collect();
        assert_eq!(ids, ["s0", "s1", "s2", "s3", "s4"]);
    }

    #[test]
    fn old_but_expensive_and_big_sessions_join_the_recent_ones() {
        // 直近の安い会話が25件。古いが高い会話と、古いがトークンの多い会話は、新しい順の上位20件には入らない
        let mut recs: Vec<UsageRecord> = (0..25)
            .map(|i| rec(&format!("m{i}"), &format!("s{i:02}"), "claude-sonnet-5", now() - Duration::hours(i), 1, false))
            .collect();
        recs.push(rec("x", "expensive", "claude-opus-5", now() - Duration::days(60), 1_000_000, false));
        recs.push(rec("y", "big", "claude-opus-9", now() - Duration::days(70), 9_000_000, false));
        recs.push(rec("z", "too-old", "claude-opus-5", now() - Duration::days(100), 9_000_000, false));
        let refs: Vec<&UsageRecord> = recs.iter().collect();
        let got = session_candidates(&refs, now(), jst(), &default_price_table(), &[7, 90], 20);
        let ids = |rows: &[SessionRow]| rows.iter().map(|r| r.session_id.clone()).collect::<Vec<_>>();
        // 7日: 25件のうち新しい順20件と、同額同量なので金額順もトークン順も同じ20件
        assert_eq!(got[0].len(), 20);
        assert!(!ids(&got[0]).contains(&"expensive".to_string()));
        // 90日: 新しい順20件に、金額順で expensive、トークン順で big が加わる。期間外の too-old は入らない
        let ninety = ids(&got[1]);
        assert_eq!(got[1].len(), 22);
        assert!(ninety.contains(&"expensive".to_string()));
        assert!(ninety.contains(&"big".to_string()));
        assert!(!ninety.contains(&"too-old".to_string()));
        // 返す順は最後の応答の新しい順
        assert_eq!(&ninety[20..], ["expensive", "big"]);
        let big = got[1].iter().find(|r| r.session_id == "big").unwrap();
        assert_eq!((big.tokens, big.model_roles[0].tokens), (9_000_000, 9_000_000));
    }

    #[test]
    fn records_without_session_are_ignored() {
        let recs = vec![UsageRecord { output: 1, ..record("1", "claude-sonnet-5", now()) }];
        assert!(sessions(&recs).is_empty());
    }
}
