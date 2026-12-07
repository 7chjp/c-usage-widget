//! 書き出しの Markdown。JSON と同じ ExportDoc から作る 1 ページの要約で、数字の正は JSON。JSON にない数字は載せない

use crate::breakdown::Role;
use crate::export::{ExportDoc, ExportMonth};
use crate::export_evidence::{CacheWrites, ClassTotal};
use crate::export_text::{HOW_TO_USE_EN, HOW_TO_USE_JA};
use crate::locale::Lang;
use crate::model_name::display_name;
use crate::savings_history::saved_usd;
use chrono::{FixedOffset, NaiveDate};
use std::fmt::Write;
use crate::view_prefs::PeriodKey;

/// Markdown の表に出す会話の件数
const MARKDOWN_TOP: usize = 10;

/// 3桁ごとに区切る
pub(crate) fn group(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn share_text(v: f64) -> String {
    format!("{:.0}%", v * 100.0)
}

/// 表のセルに入れる文字列。縦棒と改行で表が崩れないようにする
fn cell(s: &str) -> String {
    s.replace('|', "\\|").replace(['\n', '\r'], " ")
}


struct Words {
    title: &'static str,
    /// 冒頭の注記。人が読む要約で、数字は JSON が正
    lead: &'static str,
    /// 冒頭の依頼（JSON の howToUse の前半と同じ文）
    how_to_use: &'static str,
    generated: &'static str,
    plan: fn(&str, Option<f64>) -> String,
    log: fn(Option<NaiveDate>, Option<NaiveDate>, u64) -> String,
    notes: [&'static str; 3],
    /// 末尾の 1 行。JSON の notes.status と同じ趣旨
    status: &'static str,
    period: fn(PeriodKey) -> &'static str,
    /// 期間の見出し（名前、初日、最終日）
    heading: fn(&str, NaiveDate, NaiveDate) -> String,
    /// 実際に記録がある範囲（初日、最終日）
    effective: fn(NaiveDate, NaiveDate) -> String,
    truncated: &'static str,
    /// signals の行名（金額、サブの割合、キャッシュのヒット率、書き込みの割合、文脈の p90、15万超の応答の割合）
    signal_names: [&'static str; 6],
    cache_head: &'static str,
    cache_cols: [&'static str; 3],
    /// 原因の名前（idleOverTtl、afterCompact、modelSwitch、streamStart）
    cache_causes: [&'static str; 4],
    /// 通常の増加（incremental）の行（金額）
    cache_incremental: fn(&str) -> String,
    subagent_head: &'static str,
    subagent_cols: [&'static str; 7],
    /// 流れの開始時の文脈の行（メインの p50、サブの p50）
    start_line: fn(u64, u64) -> String,
    /// 圧縮の行（回数、自動、手動、直前の p50、最大）
    compaction_line: fn(u64, u64, u64, u64, u64) -> String,
    models_head: &'static str,
    model_cols: [&'static str; 9],
    main: &'static str,
    sub: &'static str,
    not_priced: &'static str,
    sessions_head: &'static str,
    list_count: fn(usize, usize) -> String,
    session_cols: [&'static str; 7],
    untitled: &'static str,
    unknown: &'static str,
    none: &'static str,
    monthly_head: &'static str,
    month_cols: [&'static str; 4],
    in_progress: &'static str,
    others_head: &'static str,
    /// 他の期間の 1 行（名前、初日、応答数、金額、サブの割合、ヒット率、文脈の p90）
    other_line: fn(&str, NaiveDate, u64, &str, &str, &str, u64) -> String,
}

const JA_WORDS: Words = Words {
    title: "Claude Code の使用量",
    lead: "これは人が読むための要約です。数字の正は同名の JSON で、定義はその notes にあります",
    how_to_use: HOW_TO_USE_JA,
    generated: "書き出した日時",
    plan: |name, fee| match fee {
        Some(f) => format!("プラン: {name}（月額 ${f:.2}）"),
        None => format!("プラン: {name}"),
    },
    log: |a, b, calls| match (a, b) {
        (Some(a), Some(b)) => format!("ログの範囲: {a}〜{b}（API 応答 {} 件）", group(calls)),
        _ => "ログの範囲: なし".to_string(),
    },
    notes: [
        "金額はすべて API の単価（米ドル）で換算した見積もりで、実際の請求額ではありません",
        "このPCで読めた Claude Code のログだけを数えています（ほかの機器での利用は含みません）",
        "会話の題名とプロジェクト名が入っています。公開の場には貼らないでください",
    ],
    status: "β版の書き出しです。項目は版によって変わることがあり、互換を壊す変更では schemaVersion を上げます。要望は GitHub Issues へ（このファイルは添付しないでください）",
    period: |p| match p {
        PeriodKey::D7 => "直近7日",
        PeriodKey::D30 => "直近30日",
        PeriodKey::D90 => "直近90日",
        PeriodKey::D365 => "直近1年（365日）",
    },
    heading: |name, from, to| format!("{name}（{from}〜{to}）"),
    effective: |a, b| format!("実際に記録がある範囲: {a}〜{b}"),
    truncated: "ログがこの期間より短いため、期間の前半は記録がありません",
    signal_names: ["API 換算額", "サブエージェントの金額の割合", "キャッシュのヒット率", "キャッシュ書き込みの金額の割合", "文脈（入力側トークン）の p90", "入力側が15万トークン超の応答の割合"],
    cache_head: "キャッシュ書き込みの原因（金額と応答数）",
    cache_cols: ["原因", "メイン", "サブ"],
    cache_causes: ["空きで TTL 切れ", "圧縮の直後", "モデルの切り替え", "流れの最初"],
    cache_incremental: |usd| format!("通常の増加: {usd}"),
    subagent_head: "サブエージェントの種類×モデル",
    subagent_cols: ["種類", "モデル", "起動", "応答", "金額", "起動あたりの応答 p50/p90", "起動あたりの金額 p50"],
    start_line: |main, sub| format!("流れの最初の応答の文脈 p50: メイン {}、サブ {}", group(main), group(sub)),
    compaction_line: |n, auto, manual, p50, max| format!("圧縮: {n} 回（自動 {auto}、手動 {manual}）、直前の文脈 p50 {}、最大 {}", group(p50), group(max)),
    models_head: "モデル×役割（金額は種類ごと、米ドル）",
    model_cols: ["モデル", "役割", "API 応答", "入力", "出力", "書き込み5分", "書き込み1時間", "読み出し", "文脈の p90"],
    main: "Main",
    sub: "Sub",
    not_priced: "未換算",
    sessions_head: "金額の多い会話",
    list_count: |shown, all| format!("期間内に応答がある {all} 件のうち上位 {shown} 件"),
    session_cols: ["題名", "最後の応答", "メインのモデル", "サブの金額の割合", "API 応答", "金額", "文脈の最大"],
    untitled: "（題名なし）",
    unknown: "不明",
    none: "この期間の利用はありません",
    monthly_head: "月ごとの API 換算額と節約額（節約額 = 換算額 − プランの月額、負なら 0）",
    month_cols: ["月", "記録の開始日", "API 換算額", "節約額"],
    in_progress: "集計中",
    others_head: "ほかの期間（合計のみ）",
    other_line: |name, from, calls, cost, sub, hit, p90| {
        format!("{name}（{from}〜）: API 応答 {} 件、{cost}、サブの金額 {sub}、ヒット率 {hit}、文脈の p90 {}", group(calls), group(p90))
    },
};

const EN_WORDS: Words = Words {
    title: "Claude Code usage",
    lead: "This is a human-readable summary. The JSON file of the same name is authoritative; definitions are in its notes",
    how_to_use: HOW_TO_USE_EN,
    generated: "Exported at",
    plan: |name, fee| match fee {
        Some(f) => format!("Plan: {name} (${f:.2} per month)"),
        None => format!("Plan: {name}"),
    },
    log: |a, b, calls| match (a, b) {
        (Some(a), Some(b)) => format!("Log range: {a} – {b} ({} API responses)", group(calls)),
        _ => "Log range: none".to_string(),
    },
    notes: [
        "All costs are estimates at API prices (USD), not what you are billed",
        "Only the Claude Code logs readable on this PC are counted (usage on other devices is not included)",
        "This file contains conversation titles and project names. Do not share it publicly",
    ],
    status: "Beta export: fields may change between versions, and schemaVersion is bumped on breaking changes. Feedback via GitHub Issues (do not attach this file)",
    period: |p| match p {
        PeriodKey::D7 => "Last 7 days",
        PeriodKey::D30 => "Last 30 days",
        PeriodKey::D90 => "Last 90 days",
        PeriodKey::D365 => "Last year (365 days)",
    },
    heading: |name, from, to| format!("{name} ({from} – {to})"),
    effective: |a, b| format!("Range actually recorded: {a} – {b}"),
    truncated: "The log is shorter than this period, so its earlier part has no records",
    signal_names: ["API-equivalent cost", "Subagent share of cost", "Cache hit rate", "Cache write share of cost", "Context (input-side tokens) p90", "Share of responses over 150k input-side tokens"],
    cache_head: "Cache write causes (cost and responses)",
    cache_cols: ["Cause", "Main", "Sub"],
    cache_causes: ["Idle past TTL", "After compaction", "Model switch", "Flow start"],
    cache_incremental: |usd| format!("Normal growth: {usd}"),
    subagent_head: "Subagent type x model",
    subagent_cols: ["Type", "Model", "Spawns", "Responses", "Cost", "Responses per spawn p50/p90", "Cost per spawn p50"],
    start_line: |main, sub| format!("Context of the first response of a flow, p50: main {}, sub {}", group(main), group(sub)),
    compaction_line: |n, auto, manual, p50, max| format!("Compactions: {n} (auto {auto}, manual {manual}), context just before p50 {}, max {}", group(p50), group(max)),
    models_head: "Models by role (cost per kind, USD)",
    model_cols: ["Model", "Role", "API responses", "Input", "Output", "Write 5m", "Write 1h", "Read", "Context p90"],
    main: "Main",
    sub: "Sub",
    not_priced: "not priced",
    sessions_head: "Top conversations by cost",
    list_count: |shown, all| format!("Top {shown} of {all} with responses in the period"),
    session_cols: ["Title", "Last reply", "Main model", "Sub cost share", "API responses", "Cost", "Context max"],
    untitled: "(untitled)",
    unknown: "Unknown",
    none: "No usage in this period",
    monthly_head: "API-equivalent cost and savings by month (saved = cost - plan fee, floored at 0)",
    month_cols: ["Month", "Recorded from", "API cost", "Saved"],
    in_progress: "in progress",
    others_head: "Other windows (totals only)",
    other_line: |name, from, calls, cost, sub, hit, p90| {
        format!("{name} ({from} –): {} API responses, {cost}, subagent cost {sub}, hit rate {hit}, context p90 {}", group(calls), group(p90))
    },
};

fn tz_of(doc: &ExportDoc) -> FixedOffset {
    doc.utc_offset.parse().unwrap_or_else(|_| FixedOffset::east_opt(0).expect("UTC"))
}

fn usd(v: f64) -> String {
    let cents = (v.max(0.0) * 100.0).round() as u64;
    format!("${}.{:02}", group(cents / 100), cents % 100)
}

fn write_months(out: &mut String, w: &Words, doc: &ExportDoc) {
    let fee = doc.plan.as_ref().and_then(|p| p.monthly_usd);
    let _ = writeln!(out, "## {}\n", w.monthly_head);
    let _ = writeln!(out, "| {} |", w.month_cols.join(" | "));
    let _ = writeln!(out, "|---|---|---:|---:|");
    for m in &doc.months {
        let ExportMonth { month, coverage_from, in_progress, cost_usd, has_unpriced } = m;
        let star = if *has_unpriced { "*" } else { "" };
        let saved = fee.map_or_else(|| "-".to_string(), |f| usd(saved_usd(*cost_usd, f)));
        let name = if *in_progress { format!("{month} ({})", w.in_progress) } else { month.clone() };
        let _ = writeln!(out, "| {name} | {coverage_from} | {}{star} | {saved} |", usd(*cost_usd));
    }
    out.push('\n');
}

fn write_cache_writes(out: &mut String, w: &Words, c: &CacheWrites) {
    let rows = [(w.cache_causes[0], &c.idle_over_ttl), (w.cache_causes[1], &c.after_compact), (w.cache_causes[2], &c.model_switch), (w.cache_causes[3], &c.stream_start)];
    let shown = |t: &ClassTotal| format!("{} ({})", usd(t.cost_usd), group(t.n));
    if c.incremental_usd <= 0.0 && rows.iter().all(|(_, r)| r.main.n + r.subagent.n == 0) {
        return;
    }
    let _ = writeln!(out, "### {}\n", w.cache_head);
    let _ = writeln!(out, "| {} |", w.cache_cols.join(" | "));
    let _ = writeln!(out, "|---|---:|---:|");
    for (name, r) in rows {
        let _ = writeln!(out, "| {name} | {} | {} |", shown(&r.main), shown(&r.subagent));
    }
    let _ = writeln!(out, "\n- {}\n", (w.cache_incremental)(&usd(c.incremental_usd)));
}

fn write_subagent_types(out: &mut String, w: &Words, doc: &ExportDoc) {
    if doc.by_subagent_type.is_empty() {
        return;
    }
    let _ = writeln!(out, "### {}\n", w.subagent_head);
    let _ = writeln!(out, "| {} |", w.subagent_cols.join(" | "));
    let _ = writeln!(out, "|---|---|{}", "---:|".repeat(5));
    for r in &doc.by_subagent_type {
        let model = if r.model == "other" { r.model.clone() } else { display_name(&r.model) };
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {} | {}/{} | ${:.3} |",
            cell(&r.agent_type),
            cell(&model),
            group(r.spawns),
            group(r.api_calls),
            usd(r.cost_usd),
            group(r.calls_per_spawn.p50),
            group(r.calls_per_spawn.p90),
            r.cost_per_spawn_p50
        );
    }
    out.push('\n');
}

/// 書き出しの中身を、UI の言語で読める 1 ページの要約にする
pub fn export_markdown(doc: &ExportDoc, lang: Lang) -> String {
    let w = match lang {
        Lang::Ja => &JA_WORDS,
        Lang::En => &EN_WORDS,
    };
    let tz = tz_of(doc);
    let s = &doc.signals;
    let star = if s.has_unpriced { "*" } else { "" };
    let mut out = String::new();
    let _ = writeln!(out, "# {}\n", w.title);
    let _ = writeln!(out, "> {}\n", w.how_to_use);
    let _ = writeln!(out, "> {}\n", w.lead);
    let _ = writeln!(out, "- {}: {} (UTC{})", w.generated, doc.generated_at.with_timezone(&tz).format("%Y-%m-%d %H:%M"), doc.utc_offset);
    if let Some(p) = &doc.plan {
        let _ = writeln!(out, "- {}", (w.plan)(&cell(&p.name), p.monthly_usd));
    }
    let _ = writeln!(out, "- {}", (w.log)(doc.scope.log_start, doc.scope.log_end, doc.scope.api_calls));
    out.push('\n');
    for n in w.notes {
        let _ = writeln!(out, "> {n}");
    }
    out.push('\n');

    let win = &doc.window;
    let _ = writeln!(out, "## {}\n", (w.heading)((w.period)(win.key), win.from, win.to));
    let _ = writeln!(out, "- {}", (w.effective)(win.effective_from, win.to));
    if win.truncated {
        let _ = writeln!(out, "- {}", w.truncated);
    }
    if doc.by_model_role.is_empty() {
        let _ = writeln!(out, "\n{}\n", w.none);
    } else {
        let n = &w.signal_names;
        let _ = writeln!(out, "- {}: {}{star}", n[0], usd(s.cost_usd));
        let _ = writeln!(out, "- {}: {}", n[1], share_text(s.subagent_cost_share));
        let _ = writeln!(out, "- {}: {}", n[2], share_text(s.cache_hit_rate));
        let _ = writeln!(out, "- {}: {}", n[3], share_text(s.cache_write_cost_share));
        let _ = writeln!(out, "- {}: {}", n[4], group(s.context_p90));
        let _ = writeln!(out, "- {}: {}", n[5], share_text(s.over_150k_response_share));
        let _ = writeln!(out, "- {}", (w.start_line)(doc.start_context.main.p50, doc.start_context.subagent.p50));
        if let Some(c) = &doc.context.compactions {
            let _ = writeln!(out, "- {}", (w.compaction_line)(c.count, c.auto, c.manual, c.pre_tokens.p50, c.pre_tokens.max));
        }
        out.push('\n');
        write_cache_writes(&mut out, w, &doc.cache_writes);
        write_subagent_types(&mut out, w, doc);

        let _ = writeln!(out, "### {}\n", w.models_head);
        let _ = writeln!(out, "| {} |", w.model_cols.join(" | "));
        let _ = writeln!(out, "|---|---|{}", "---:|".repeat(7));
        for m in &doc.by_model_role {
            let role = if m.role == Role::Main { w.main } else { w.sub };
            let c = &m.cost_usd;
            let costs: Vec<String> = if m.unpriced {
                vec![w.not_priced.to_string(); 5]
            } else {
                [c.input, c.output, c.cache_write_5m, c.cache_write_1h, c.cache_read].iter().map(|v| usd(*v)).collect()
            };
            let _ = writeln!(out, "| {} | {} | {} | {} | {} |", cell(&display_name(&m.model)), role, group(m.api_calls), costs.join(" | "), group(m.context.p90));
        }
        out.push('\n');
    }

    if !doc.sessions.top.is_empty() {
        let _ = writeln!(out, "### {}\n", w.sessions_head);
        let shown = doc.sessions.top.len().min(MARKDOWN_TOP);
        let _ = writeln!(out, "{}\n", (w.list_count)(shown, doc.sessions.count));
        let _ = writeln!(out, "| {} |", w.session_cols.join(" | "));
        let _ = writeln!(out, "|---|---|---|---:|---:|---:|---:|");
        for x in doc.sessions.top.iter().take(MARKDOWN_TOP) {
            let title = x.title.as_deref().unwrap_or(w.untitled);
            let last = x.last_at.with_timezone(&tz).format("%Y-%m-%d %H:%M");
            let model = x.main_model.as_deref().map_or_else(|| w.unknown.to_string(), display_name);
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {} |",
                cell(title),
                last,
                cell(&model),
                share_text(x.subagent_cost_share),
                group(x.api_calls),
                usd(x.cost_usd),
                group(x.context_max)
            );
        }
        out.push('\n');
    }

    if !doc.months.is_empty() {
        write_months(&mut out, w, doc);
    }

    if !doc.other_windows.is_empty() {
        let _ = writeln!(out, "## {}\n", w.others_head);
        for o in &doc.other_windows {
            let _ = writeln!(
                out,
                "- {}",
                (w.other_line)((w.period)(o.key), o.effective_from, o.api_calls, &usd(o.cost_usd), &share_text(o.subagent_cost_share), &share_text(o.cache_hit_rate), o.context_p90)
            );
        }
        out.push('\n');
    }
    let _ = writeln!(out, "---\n\n{}", w.status);
    out
}
