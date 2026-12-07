import type { PeriodView, SessionView, Snapshot } from "../types";
import { type Handlers, type UiState } from "../handlers";
import { dict, moneyShort, percentText, periodText } from "../i18n";
import { el } from "../dom";
import { SESSION_TIE, sessionTabIndex, sortedTop } from "../view";
import { modelTable } from "./models";

/** 指揮役と、使われたサブのモデルを「Opus 5.5 / Sonnet 5, Haiku 4.5」の形で。サブは円換算の多い順（行からはみ出す分は CSS が … で省く） */
export function leadAndSub(c: SessionView, unknown: string): string {
  const lead = c.leadLabel ?? unknown;
  const subs = c.modelRoles
    .filter((m) => m.role === "subagent")
    .sort((a, b) => (b.cost?.usd ?? 0) - (a.cost?.usd ?? 0) || b.tokens - a.tokens)
    .map((m) => m.label);
  return subs.length ? `${lead} / ${subs.join(", ")}` : lead;
}

/**
 * 一覧の2行目。左に日時やモデルの説明、右に数字の列（右揃え、行どうしで桁がそろう）を置く。
 * 数字を文の中に続けて書くと読みにくいので分ける。rightTitles は右の列ごとのツールチップ
 */
export function metaLine(left: string, rights: string[], lead = "", rightTitles: string[] = []): HTMLElement {
  const row = el("div", "meta-line muted small");
  // 期間などの短い先頭は縮めず、その右の説明だけを幅に合わせて省略する
  if (lead) row.append(el("span", "meta-lead", lead));
  row.append(el("span", "meta-left", left));
  rights.forEach((r, i) => {
    const num = el("span", "meta-num", r);
    if (rightTitles[i]) num.title = rightTitles[i];
    row.append(num);
  });
  return row;
}

/**
 * 一覧の選べる1行。1行目に番号と名前、2行目に meta（metaLine）を出す。会話とプロジェクトで共通
 */
export function listRow(n: number, title: string, on: boolean, meta: HTMLElement, onPick: () => void): HTMLButtonElement {
  const b = el("button", on ? "session-row current" : "session-row");
  b.type = "button";
  b.setAttribute("role", "tab");
  b.setAttribute("aria-selected", String(on));
  b.title = title;
  const line = el("div", "session-title");
  line.append(el("span", "num-label", String(n)), document.createTextNode(title));
  b.append(line, meta);
  b.addEventListener("click", () => {
    if (!on) onPick();
  });
  return b;
}

/** 一覧で選んだ行の下の表に付ける、どの行の内訳かを示す1行 */
export function tableCaption(text: string): HTMLElement {
  return el("div", "muted small table-caption", text);
}

/**
 * 会話の1件を選べる行にする。1行目に番号と題名、2行目に期間、指揮役とサブ、サブの割合、金額。
 * 選んだ行の下にその会話のモデル×役割の表を出すので、一覧とタブを分けない
 */
function sessionRow(c: SessionView, n: number, on: boolean, s: Snapshot, onPick: () => void): HTMLButtonElement {
  const t = dict(s.language);
  // 一覧は最後に応答した順なので、始めた日から最後の応答までの期間を出す
  const period = periodText(c.startedAt, c.lastAt, s.language);
  const cost = `${moneyShort(c.cost, s.language, s.currency)}${c.hasUnpriced ? "*" : ""}`;
  const meta = metaLine(leadAndSub(c, t.unknown), [t.sessions.subShare(percentText(c.subagentShare)), cost], period, [t.sessions.subShareHint]);
  return listRow(n, c.title ?? t.sessions.untitled, on, meta, onPick);
}

/**
 * 会話を選んだ並べ方で設定の件数だけ選べる一覧にし、選んだ会話のモデル×役割（役割ごとの小計付き）を下に出す。
 */
export function sessionsBody(p: PeriodView, s: Snapshot, ui: UiState, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const wrap = el("div", "sessions");
  const recent = sortedTop(p.sessions, s.sessionSort, s.listLimit, SESSION_TIE);
  if (recent.length === 0) return wrap;
  const i = sessionTabIndex(ui.sessionTab, recent.length);
  const list = el("div", "session-list");
  list.setAttribute("role", "tablist");
  list.setAttribute("aria-label", t.sessions.tabLabel);
  recent.forEach((c, k) => list.append(sessionRow(c, k + 1, k === i, s, () => h.onUi({ ...ui, sessionTab: k }))));
  wrap.append(list, tableCaption(t.breakdown.of(i + 1)), modelTable(recent[i].modelRoles, s, h));
  return wrap;
}
