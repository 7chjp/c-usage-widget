import type { Money, ModelRoleView, Snapshot, SortKey } from "../types";
import { viewOf, type Handlers } from "../handlers";
import { dict, formatTokens, groupThousands, moneyShort, percentText } from "../i18n";
import { el } from "../dom";
import { icon } from "../icons";
import { effectiveSort, groupModelRoles, nextSort, TURNS_MIN_WIDTH } from "../modelTable";

function appendRow(g: HTMLElement, cells: string[], cls: string, nameTitle?: string): void {
  cells.forEach((c, i) => {
    const cell = el("span", `${cls} ${i === 0 ? "name" : "num"}`, c);
    if (i === 0 && nameTitle) cell.title = nameTitle;
    g.append(cell);
  });
}

/**
 * モデル×役割の表。役割（メイン、サブ）の小計の行の下にモデルの行を並べる。
 * 列の見出しを押すとその列で並べ替え、もう一度押すと逆順にする。並べ替えは役割の中だけで行う。
 * ターン数の列はパネルの幅が380px以上のときだけ出す
 */
export function modelTable(rows: ModelRoleView[], s: Snapshot, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const L = s.language;
  const C = s.currency;
  const showTurns = s.panelWidth >= TURNS_MIN_WIDTH;
  const sort = effectiveSort(s.modelSort, showTurns);
  const columns: SortKey[] = showTurns ? ["model", "tokens", "cost", "share", "turns"] : ["model", "tokens", "cost", "share"];
  const names: Record<SortKey, string> = {
    model: t.models.model,
    tokens: t.models.tokens,
    cost: t.models.cost,
    share: t.models.share,
    turns: t.models.turns,
  };
  const g = el("div", `grid model-table cols-${columns.length}`);
  for (const key of columns) {
    const active = sort.key === key;
    const b = el("button", `sort${key === "model" ? "" : " num"}${active ? " current" : ""}`);
    b.type = "button";
    b.append(el("span", "", names[key]));
    if (active) b.append(icon(sort.desc ? "sortDown" : "sortUp"));
    b.setAttribute("aria-label", t.models.sortBy(names[key]));
    b.title = key === "share" ? `${t.models.shareHint}\n${t.models.sortBy(names[key])}` : t.models.sortBy(names[key]);
    b.addEventListener("click", () => h.onView({ ...viewOf(s), modelSort: nextSort(sort, key) }));
    g.append(b);
  }
  const moneyCell = (m: Money | null, partly: boolean) => (m ? `${moneyShort(m, L, C)}${partly ? "*" : ""}` : t.models.notPriced);
  const turnsCell = (n: number) => groupThousands(Math.round(n));
  const shareCell = (v: number | null) => (v === null ? "" : percentText(v));
  for (const grp of groupModelRoles(rows, sort)) {
    const role = grp.role === "main" ? t.models.main : t.models.subagent;
    const subtotal = [role, formatTokens(grp.tokens), moneyCell(grp.cost, grp.partlyUnpriced), shareCell(grp.share), turnsCell(grp.turns)];
    // Main と Sub が何を指すかは、名前にマウスを置くと出す
    appendRow(g, subtotal.slice(0, columns.length), "subtotal", grp.role === "main" ? t.models.mainHint : t.models.subHint);
    for (const r of grp.rows) {
      const cells = [r.label, formatTokens(r.tokens), moneyCell(r.cost, false), shareCell(r.share), turnsCell(r.turns)];
      appendRow(g, cells.slice(0, columns.length), "member");
    }
  }
  return g;
}
