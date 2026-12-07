import type { Currency, Language, SectionKey, Snapshot, Theme } from "../types";
import type { Handlers, SettingsTab, UiState } from "../handlers";
import { dict } from "../i18n";
import { button, el, selectBox } from "../dom";
import { toHex } from "../customColors";

/** 欄の表示順。枠の欄は常に先頭に出す */
export const SECTION_ORDER: SectionKey[] = ["activity", "breakdown", "cache", "money"];

const THEMES: Theme[] = ["system", "terracotta", "graphite", "neon", "amethyst"];
const LANGUAGES: Language[] = ["auto", "ja", "en"];
const CURRENCIES: Currency[] = ["auto", "jpy", "usd"];
/** ログと枠で選べる読み直しの間隔（秒）。枠は非公式の窓口に問い合わせるので2分より短くしない */
const LOG_INTERVALS = [30, 60, 300];
const QUOTA_INTERVALS = [120, 300, 600, 900];
const SETTINGS_TABS: SettingsTab[] = ["look", "display", "data"];

/** 並べて選ぶ小さなボタン（配色）。選んでいるものは aria-pressed で伝える */
function choice(label: string, current: boolean, onClick: () => void): HTMLButtonElement {
  const b = button(current ? "chip current" : "chip", label, onClick);
  b.setAttribute("aria-pressed", String(current));
  return b;
}

/** 色の差し替え。配色を土台に、グラフ、強調、背景の3色だけを選び直す。選び終えたとき（change）に保存する */
function customColors(s: Snapshot, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const box = el("div", "custom-colors");
  box.append(el("div", "menu-label", t.menu.custom));
  const rows = el("div", "color-rows");
  const css = getComputedStyle(document.documentElement);
  // 差し替えていない色は、いまの配色の色を初期値にする（color 入力は "#rrggbb" しか受け付けない）
  const current = (v: string | null, name: string) => v ?? toHex(css.getPropertyValue(name).trim());
  const picker = (label: string, value: string, onPick: (v: string) => void, hint = "") => {
    const row = el("label", "color-row");
    if (hint) row.title = hint;
    const input = document.createElement("input");
    input.type = "color";
    input.value = value;
    input.addEventListener("change", () => onPick(input.value));
    row.append(input, el("span", "", label));
    return row;
  };
  const now = { accent: s.customAccent, sub: s.customSub, background: s.customBackground };
  rows.append(
    picker(t.menu.accent, current(s.customAccent, "--main"), (v) => h.onCustomColors({ ...now, accent: v }), t.menu.accentHint),
    picker(t.menu.sub, current(s.customSub, "--sub"), (v) => h.onCustomColors({ ...now, sub: v }), t.menu.subHint),
    picker(t.menu.background, current(s.customBackground, "--bg"), (v) => h.onCustomColors({ ...now, background: v })),
  );
  if (now.accent || now.sub || now.background) {
    rows.append(button("", t.menu.resetColors, () => h.onCustomColors({ accent: null, sub: null, background: null })));
  }
  box.append(rows);
  return box;
}

/** どこの Claude Code のログを読んでいるか（種類と場所の2列）。合算の注記は読み元が複数のときだけ */
function logSources(s: Snapshot): HTMLElement {
  const t = dict(s.language);
  const box = el("div", "sources");
  box.append(el("div", "menu-label", t.sources.head));
  for (const src of s.sources) {
    const row = el("div", "source-row");
    row.append(el("span", "source-kind", t.sources.kind[src.kind]));
    // 状態の文言は区切りを含む（英語は空白と括弧、日本語は全角の括弧）
    const text = `${src.path}${t.sources.status[src.status]}`.trim();
    const path = el("span", `source-path${src.status === "read" ? "" : " muted"}`, text);
    path.title = text;
    row.append(path);
    box.append(row);
  }
  if (s.sources.filter((x) => x.status === "read").length > 1) box.append(el("div", "source-note muted", t.sources.merged));
  return box;
}

/** 表示タブの行。左にラベル、右に操作を置く（細いときは操作が下に折り返す）。説明があるときだけヘルプのカーソルにする */
function formRow(label: string, control: HTMLElement, hint = ""): HTMLElement {
  const row = el("label", "form-row");
  if (hint) {
    row.title = hint;
    // title は label には付くが、操作の説明としては読まれにくいので、操作の側にも付ける
    control.title = hint;
    row.classList.add("has-hint");
  }
  row.append(el("span", "form-label", label), control);
  return row;
}

/** オンオフの行。チェックを左に置き、行全体を押せる（高さ24px以上） */
function toggleRow(label: string, on: boolean, onChange: (on: boolean) => void, hint = ""): HTMLElement {
  const box = checkbox(on, onChange);
  const row = el("label", "form-row toggle");
  if (hint) {
    row.title = hint;
    box.title = hint;
    row.classList.add("has-hint");
  }
  row.append(box, el("span", "form-label", label));
  return row;
}

function checkbox(checked: boolean, onChange: (on: boolean) => void): HTMLInputElement {
  const box = el("input");
  box.type = "checkbox";
  box.checked = checked;
  box.addEventListener("change", () => onChange(box.checked));
  return box;
}

/** 見た目タブ。配色、色の差し替え、背景の不透明度 */
function lookTab(s: Snapshot, ui: UiState, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const box = el("div", "menu-body");
  const themes = el("div", "chips");
  themes.setAttribute("role", "group");
  themes.setAttribute("aria-label", t.menu.theme);
  for (const th of THEMES) themes.append(choice(t.themeName[th], th === s.theme, () => h.onTheme(th)));
  box.append(el("div", "menu-label", t.menu.theme), themes, customColors(s, h));
  // 背景の不透明度。100% 未満で後ろの画面をぼかして透かす。つまみを離したときだけ保存する
  const pct = Math.round(s.opacity * 100);
  const label = el("span", "opacity-label", t.menu.opacity(pct));
  const range = document.createElement("input");
  range.type = "range";
  range.className = "opacity-range";
  range.min = "40";
  range.max = "100";
  range.step = "5";
  range.value = String(pct);
  range.setAttribute("aria-label", t.menu.opacity(pct));
  range.addEventListener("input", () => {
    label.textContent = t.menu.opacity(Number(range.value));
    document.documentElement.style.setProperty("--opacity", String(Number(range.value) / 100));
  });
  range.addEventListener("change", () => h.onOpacity(Number(range.value) / 100));
  const opacity = el("div", "opacity-row");
  opacity.append(label, range);
  box.append(opacity);
  return box;
}

/**
 * 表示タブ。言語、通貨、最前面、自動更新を左ラベル右操作の行で揃え、表示する欄を下に並べる。
 * 自動更新は、ログ（PC の中のファイル）と枠（Anthropic への問い合わせ）を別々に選べる
 */
function displayTab(s: Snapshot, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const box = el("div", "menu-body");
  const grid = el("div", "form-grid");
  const every = (v: number) => ({ value: v, label: t.menu.every(v) });
  grid.append(
    formRow(t.menu.language, selectBox(LANGUAGES.map((l) => ({ value: l, label: t.languageName[l] })), s.languageSetting, h.onLanguage)),
    formRow(t.menu.currency, selectBox(CURRENCIES.map((c) => ({ value: c, label: t.currencyName[c] })), s.currencySetting, h.onCurrency)),
    formRow(t.menu.logs, selectBox(LOG_INTERVALS.map(every), s.logIntervalSecs, (v) => h.onIntervals(v, s.quotaIntervalSecs)), t.menu.logsHint),
    formRow(t.menu.limits, selectBox(QUOTA_INTERVALS.map(every), s.quotaIntervalSecs, (v) => h.onIntervals(s.logIntervalSecs, v)), t.menu.limitsHint),
    toggleRow(t.menu.alwaysOnTop, s.alwaysOnTop, h.onAlwaysOnTop),
    toggleRow(t.menu.showQuota, s.showQuota, h.onShowQuota),
    toggleRow(t.menu.useLoginToken, s.useLoginToken, h.onUseLoginToken, t.menu.useLoginTokenHint),
  );
  const sections = el("div", "form-grid");
  for (const key of SECTION_ORDER) sections.append(toggleRow(t.section[key], s.sections[key], (on) => h.onSection(key, on)));
  box.append(grid, el("div", "menu-label", t.menu.sections), sections);
  return box;
}

/** データタブ。読んでいるログの場所 */
function dataTab(s: Snapshot): HTMLElement {
  const box = el("div", "menu-body");
  box.append(logSources(s));
  return box;
}

/** 設定メニュー。上のタブで 見た目 / 表示 / データ を切り替え、選んだタブだけを出す */
export function settingsMenu(s: Snapshot, ui: UiState, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const menu = el("div", "settings-menu");
  const tabs = el("div", "tabs");
  for (const k of SETTINGS_TABS) {
    tabs.append(button(`tab${k === ui.settingsTab ? " current" : ""}`, t.menu.tabs[k], () => h.onUi({ ...ui, settingsTab: k })));
  }
  const body = ui.settingsTab === "display" ? displayTab(s, h) : ui.settingsTab === "data" ? dataTab(s) : lookTab(s, ui, h);
  // 全タブの下に置く静かな1行。左は位置と幅のリセット、右は終了（×は隠すだけなので、止めたいときはここ）
  const foot = el("div", "menu-body menu-footer");
  foot.append(button("", t.menu.resetGeometry, h.onResetGeometry, t.menu.resetGeometryHint), button("", t.menu.quit, h.onQuit, t.menu.quitHint));
  menu.append(tabs, body, foot);
  return menu;
}
