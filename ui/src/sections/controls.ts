import type { PeriodKey, SessionSort } from "../types";
import type { Dict } from "../i18n/dict";
import { button, el, selectBox } from "../dom";

/** 欄の中のタブ。選んでいるタブを押しても何もしない */
export function tabBar<T extends string>(keys: T[], labels: Record<T, string>, current: T, onPick: (key: T) => void, extra?: HTMLElement | null): HTMLElement {
  const bar = el("div", "tabs");
  bar.setAttribute("role", "tablist");
  for (const k of keys) {
    const on = k === current;
    const b = button(on ? "tab current" : "tab", labels[k], () => {
      if (!on) onPick(k);
    });
    b.setAttribute("role", "tab");
    b.setAttribute("aria-selected", String(on));
    bar.append(b);
  }
  if (extra) bar.append(extra);
  return bar;
}

/** 見出しの右に置く小さな期間の切り替え */
export function periodSwitch(choices: PeriodKey[], current: PeriodKey, t: Dict, onPick: (p: PeriodKey) => void): HTMLElement {
  const g = el("div", "period");
  g.setAttribute("role", "group");
  g.setAttribute("aria-label", t.periodLabel);
  for (const p of choices) {
    const on = p === current;
    const b = button(on ? "current" : "", t.period[p], () => {
      if (!on) onPick(p);
    });
    b.setAttribute("aria-pressed", String(on));
    g.append(b);
  }
  return g;
}

/** タブの行の右端に置く、一覧の並べ方の選択 */
export function listSortSelect<K extends SessionSort>(choices: K[], current: K, t: Dict, onPick: (s: K) => void): HTMLElement {
  const sel = selectBox(choices.map((k) => ({ value: k, label: t.listSort.key[k] })), current, onPick);
  sel.setAttribute("aria-label", t.listSort.label);
  sel.title = t.listSort.label;
  return sel;
}

/** 並べ方の選択の右に置く、一覧の件数の選択（1〜20） */
export function listLimitSelect(choices: number[], current: number, t: Dict, onPick: (n: number) => void): HTMLElement {
  const sel = selectBox(choices.map((n) => ({ value: n, label: t.listLimit.option(n) })), current, onPick);
  sel.setAttribute("aria-label", t.listLimit.label);
  sel.title = t.listLimit.label;
  return sel;
}

/** 欄の見出し。左に名前、右に期間の切り替えか短い補足の文字（なければ何も置かない） */
export function headWithControl(title: string, control: HTMLElement | string | null): HTMLElement {
  const r = el("div", "row muted small section-head");
  r.append(el("span", "left", title));
  if (typeof control === "string") {
    if (control) r.append(el("span", "right", control));
  } else if (control) {
    r.append(control);
  }
  return r;
}

/** 期間の始まりがログの最古の日より前のときの、見出しの下の薄い注記 */
export function logNote(text: string): HTMLElement {
  return el("div", "muted small log-note", text);
}
