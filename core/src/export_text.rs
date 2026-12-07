//! 書き出しに入れる自己記述の文面（notes、除外、未対応）。JSON を読む側が単位と範囲を取り違えないための説明

use crate::locale::Lang;
use serde::ser::{Serialize, SerializeMap, Serializer};

/// 並びを保ったまま JSON のオブジェクトにする定義の組
#[derive(Debug, Clone, PartialEq)]
pub struct Notes(pub Vec<(&'static str, &'static str)>);

impl Serialize for Notes {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let mut m = s.serialize_map(Some(self.0.len()))?;
        for (k, v) in &self.0 {
            m.serialize_entry(k, v)?;
        }
        m.end()
    }
}

pub struct Texts {
    /// このファイルを渡された AI への依頼。ツールによらず通じる書き方にする（Markdown の冒頭にも同じ文を置く）
    pub how_to_use: &'static str,
    pub notes: &'static [(&'static str, &'static str)],
    pub excluded: &'static [&'static str],
    pub not_modeled: &'static [&'static str],
}

macro_rules! how_to_use_ja {
    () => {
        "このファイルを読み、Claude Code の設定（CLAUDE.md、.claude/rules/、.claude/skills/、.claude/agents/*.md と ~/.claude/agents/*.md の `model:`）について、具体的な改善案を 3〜5 件出してください。各案に、根拠にした項目名と効果の概算を付けてください。usage-review スキルがあれば使ってください。設定の変更は、承認を得てから行ってください。"
    };
}
macro_rules! how_to_use_en {
    () => {
        "Read this file and propose 3-5 concrete improvements to the Claude Code setup (CLAUDE.md, .claude/rules/, .claude/skills/, `model:` in .claude/agents/*.md and ~/.claude/agents/*.md), each with the evidence keys and a rough effect estimate. Use the usage-review skill if available. Apply changes only after approval."
    };
}
/// Markdown の冒頭に置く依頼（JSON の howToUse の前半と同じ文）
pub const HOW_TO_USE_JA: &str = how_to_use_ja!();
pub const HOW_TO_USE_EN: &str = how_to_use_en!();

const JA: Texts = Texts {
    how_to_use: concat!(how_to_use_ja!(), "このファイルには会話の題名とプロジェクト名が含まれます。"),
    notes: &[
        ("status", "β版の書き出しです。項目は版によって増減・改名されることがあり、互換を壊す変更では schemaVersion を上げます。要望は GitHub Issues へ（書き出したファイルには会話の題名とプロジェクト名が入るので、添付しないでください）"),
        ("apiCall", "1 回の API 応答。ツール呼び出しの往復ごとに 1。利用者の発言の回数ではない。サブエージェントは isSidechain が真の応答で、役割 subagent"),
        ("contextTokens", "1 回の応答の入力側 = input + cacheWrite5m + cacheWrite1h + cacheRead"),
        ("costUsd", "pricing の単価で換算した見積もり（米ドル）。請求額ではなく、サブスクリプションの料金は含まない。単価のないモデルは金額に入らず hasUnpriced（行は unpriced）が真になる"),
        ("signals", "subagentCostShare = subagent の金額 ÷ costUsd。cacheHitRate = cacheRead ÷ 入力側トークンの合計。cacheWriteCostShare = (cacheWrite5m + cacheWrite1h の金額) ÷ costUsd。contextP90 = 応答ごとの contextTokens の p90（nearest-rank）。over150kResponseShare = contextTokens が 150,000 を超えた応答数 ÷ 応答数。割合は 0〜1。context.buckets は応答数の割合で、lt50k は 5 万未満、gte400k は 40 万以上"),
        ("window", "詳細は window の 1 期間（今日を含む暦日。日付は utcOffset の暦日、時刻は UTC）。effectiveFrom = max(from, scope.logStart)。truncated が真ならログが期間より短い。otherWindows は合計だけ。sessions と projects は金額の多い順の上位 top で、count が期間内の全件数。byModelRole の costUsd は種類ごと、signals.costByKindUsd とは別に集計した値"),
        ("cacheWrites", "キャッシュ書き込み（cacheWrite5m + cacheWrite1h）の金額を、応答ごとに原因 1 つへ分けたもの。全原因の合計は signals.costByKindUsd の書き込み 2 種の合計。流れ = メインは sessionId、サブエージェントは agentId ごとの応答の時刻順。優先順位は afterCompact（前の応答との間に圧縮の境界がある）、modelSwitch（前の応答とモデルが違う）、idleOverTtl（前の応答からの間隔が書き込みの TTL を超える〔1 時間の書き込みは 3600 秒、5 分は 300 秒〕、かつ書き込みが前の応答の入力側の 50% 超で 20,000 トークン超）、streamStart（流れの最初の応答）、残りは incremental（通常の増加。incrementalUsd は金額だけ）。n は応答数、tokens は書き込みトークン、main と subagent は役割。idleOverTtl は待機中のバックグラウンド処理などでも起きるので、利用者が席を離れたとは限らない"),
        ("startContext", "流れの最初の応答の入力側トークンの p50 と p90、と、そのうち cacheRead の割合。サブエージェントでは、起動時に引き継ぐ文脈（CLAUDE.md、ルール、スキルの一覧など）の大きさの目安"),
        ("bySubagentType", "サブエージェントの応答を agentType × model で分けた行。金額の多い順で、other を含めて最大 8 行（超えた分は other にまとめる。種類が分からないものは unknown）。spawns = 異なる agentId の数、callsPerSpawn = 1 回の起動あたりの応答数の p50 と p90、costPerSpawnP50 = 1 回の起動あたりの金額（米ドル）の p50"),
        ("compactions", "context.compactions = 期間内の圧縮（compact_boundary）の件数と、圧縮の直前の入力側トークン。sessions.top[].compactions は会話ごとの件数、idleRewriteUsd はその会話の cacheWrites.idleOverTtl の金額"),
        ("project", "会話の project は、その会話の全応答のうち最も多い作業ディレクトリの名前（ホームは ~）。プロジェクトの sessions はこの名前で数える"),
        ("saved", "months[].costUsd は月ごとの API 換算額。節約額 = max(0, costUsd - plan.monthlyUsd)。coverageFrom = max(月初, 記録の開始日)、inProgress が真なら今月でまだ増える"),
    ],
    excluded: &["ほかの機器の利用", "API エラーの応答", "<synthetic>"],
    not_modeled: &["長文脈（20 万トークン超など）の割増単価。段階の割増があれば、文脈が大きい応答の金額は過小になる", "圧縮（compact）の要約を作る応答はログに残らないので、その分の金額は含まれない"],
};

const EN: Texts = Texts {
    how_to_use: concat!(how_to_use_en!(), " The file contains conversation titles and project names."),
    notes: &[
        ("status", "Beta export. Fields may be added, renamed or removed between versions; schemaVersion is bumped on breaking changes. Feedback is welcome via GitHub Issues (do not attach the exported file: it contains conversation titles and project names)"),
        ("apiCall", "One API response, counted per tool-call round trip. Not the number of user messages. Subagents are responses with isSidechain true, role subagent"),
        ("contextTokens", "Input side of one response = input + cacheWrite5m + cacheWrite1h + cacheRead"),
        ("costUsd", "Estimate in USD at the prices in pricing. Not what you are billed, and subscription fees are not included. Models without a price are left out and set hasUnpriced (unpriced on a row)"),
        ("signals", "subagentCostShare = subagent cost / costUsd. cacheHitRate = cacheRead / total input-side tokens. cacheWriteCostShare = (cacheWrite5m + cacheWrite1h cost) / costUsd. contextP90 = p90 (nearest-rank) of contextTokens per response. over150kResponseShare = responses with contextTokens above 150,000 / responses. Shares are 0 to 1. context.buckets are shares of responses: lt50k is under 50k, gte400k is 400k or more"),
        ("window", "Details cover the single window (calendar days including today; dates are calendar days at utcOffset, timestamps are UTC). effectiveFrom = max(from, scope.logStart). truncated true means the log is shorter than the window. otherWindows hold totals only. sessions and projects are the top entries by cost, count is the total in the window. costUsd of byModelRole is per kind and aggregated separately from signals.costByKindUsd"),
        ("cacheWrites", "The cost of cache writes (cacheWrite5m + cacheWrite1h) split by cause, one cause per response. All causes sum to the two write kinds in signals.costByKindUsd. A flow is the responses in time order per sessionId (main) or per agentId (subagent). Priority: afterCompact (a compaction boundary lies between the previous response and this one), modelSwitch (the model differs from the previous response), idleOverTtl (the gap since the previous response exceeds the TTL of the write [3600 s for 1h writes, 300 s for 5m], and the write is over 50% of the previous input side and over 20,000 tokens), streamStart (first response of the flow), otherwise incremental (normal growth; incrementalUsd is cost only). n = responses, tokens = written tokens, main and subagent are roles. idleOverTtl can also come from background waits, so the user was not necessarily away"),
        ("startContext", "p50 and p90 of the input-side tokens of the first response of each flow, and the share of it that is cacheRead. For subagents, a rough size of the context inherited at launch (CLAUDE.md, rules, skill list and so on)"),
        ("bySubagentType", "Subagent responses split by agentType x model. Sorted by cost, at most 8 rows including other (the rest are merged into other; unknown when the type is missing). spawns = distinct agentId, callsPerSpawn = p50 and p90 of responses per launch, costPerSpawnP50 = p50 of cost per launch (USD)"),
        ("compactions", "context.compactions = count of compactions (compact_boundary) in the window and the input-side tokens just before them. sessions.top[].compactions is the count per conversation, idleRewriteUsd is the cacheWrites.idleOverTtl cost of that conversation"),
        ("project", "A session's project is the name of the working directory with the most responses over all its responses (home is ~). The sessions of a project are counted by that name"),
        ("saved", "months[].costUsd is the API-equivalent cost per month. Saved = max(0, costUsd - plan.monthlyUsd). coverageFrom = max(month start, recording start); inProgress true means the current month, still growing"),
    ],
    excluded: &["usage on other devices", "API error responses", "<synthetic>"],
    not_modeled: &["Long-context surcharges (for example above 200k tokens). If a model has such a tier, the cost of large-context responses is underestimated", "Responses that write compaction summaries are not in the logs, so their cost is not included"],
};

pub fn texts(lang: Lang) -> &'static Texts {
    match lang {
        Lang::Ja => &JA,
        Lang::En => &EN,
    }
}
