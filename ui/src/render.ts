import type { SectionKey, Snapshot } from "./types";
import type { Handlers, UiState } from "./handlers";
import { dict, hm } from "./i18n";
import { button, el } from "./dom";
import { iconButton } from "./icons";
import { quotaSection } from "./sections/quota";
import { activitySection } from "./sections/activity";
import { breakdownSection } from "./sections/breakdown";
import { cacheSection } from "./sections/cache";
import { moneySection } from "./sections/money";
import { helpView } from "./sections/help";
import { SECTION_ORDER, settingsMenu } from "./sections/settings";

export type { Handlers, UiState } from "./handlers";

type SectionRenderer = (s: Snapshot, ui: UiState, h: Handlers) => HTMLElement;

const RENDERERS: Record<SectionKey, SectionRenderer> = {
  activity: (s, _ui, h) => activitySection(s, h),
  breakdown: (s, ui, h) => breakdownSection(s, ui, h),
  cache: (s, _ui, h) => cacheSection(s, h),
  money: (s) => moneySection(s),
};

/**
 * 最後に読んだ時刻。ふだんはログの時刻だけを出す。枠は5分おきに取るので数分ずれるのは普通で、
 * 10分より古いとき（取れていないとき）だけ枠の時刻も並べて、古い値だと分かるようにする
 */
function lastRead(s: Snapshot): string {
  const t = dict(s.language);
  if (!s.usage.scannedAt) return t.scanning;
  const log = new Date(s.usage.scannedAt);
  const quota = s.quota.fetchedAt ? new Date(s.quota.fetchedAt) : null;
  const stale = quota !== null && log.getTime() - quota.getTime() > 10 * 60_000;
  return stale ? t.lastReadBoth(hm(log), hm(quota)) : t.lastRead(hm(log));
}

/**
 * 読み直しのボタン。最後に読んだ時刻を矢印の左に並べ、「いつの値か」と「今読み直す」を一つにまとめる。
 * 時刻は画面全体（枠とログ）の値の時点なので、見出しの右上に置く
 */
function refreshButton(label: string, time: string, onClick: () => void): HTMLButtonElement {
  const b = iconButton("refresh", label, onClick);
  b.classList.add("refresh");
  b.prepend(el("span", "refresh-time", time));
  return b;
}

/** ×。ホバーとフォーカスで赤になる（色は CSS の .close） */
function closeButton(label: string, onClick: () => void): HTMLButtonElement {
  const b = iconButton("close", label, onClick);
  b.classList.add("close");
  return b;
}

export function header(s: Snapshot, h: Handlers): HTMLElement {
  const t = dict(s.language);
  // 見出しはピン留めの有無によらずつかんで動かせる。ボタンの上はドラッグにならない
  const head = el("header", "head draggable");
  head.dataset.tauriDragRegion = "deep";
  // ドラッグ領域のダブルクリックは最大化になる。幅を変えられる（リサイズ可能な）窓なので、最大化しないよう止める
  head.addEventListener("mousedown", (e) => {
    if (e.detail > 1) e.stopPropagation();
  });
  const titles = el("div");
  const eyebrow = el("div", "eyebrow");
  const dot = el("span", `dot ${s.quota.issue ? "error" : "ok"}`);
  // 点の意味（枠の取得の成否）は、マウスを置くと出す
  dot.title = s.quota.issue ? t.issue[s.quota.issue] : t.quotaOk;
  eyebrow.append(el("span", "", "CLAUDE CODE"), dot);
  titles.append(eyebrow, el("div", "title", t.title));
  if (s.plan) titles.append(el("div", "plan muted", t.currentPlan(s.plan)));
  const right = el("div", "head-right");
  right.append(
    refreshButton(t.action.refresh, lastRead(s), h.onRefresh),
    iconButton("pin", s.pinned ? t.action.unpin : t.action.pin, () => h.onPin(!s.pinned), s.pinned),
    closeButton(t.action.close, h.onClose),
  );
  head.append(titles, right);
  return head;
}

/** 初回の読み込み中の案内。ログを読み終えるまで欄の代わりに出す。進み具合は分からないので、動く棒で「止まっていない」ことだけを示す */
export function loadingNotice(s: Snapshot): HTMLElement {
  const t = dict(s.language).loading;
  const box = el("section", "loading");
  box.setAttribute("role", "status");
  const bar = el("div", "loading-bar");
  bar.setAttribute("aria-hidden", "true");
  bar.append(el("i"));
  box.append(el("p", "loading-text", t.text), bar, el("p", "muted small loading-note", t.note));
  return box;
}

/** 初回のお知らせ。ログイン情報を読むことの説明で、同意を求める画面ではない。OK で二度と出さない */
function tokenNotice(s: Snapshot, ui: UiState, h: Handlers): HTMLElement | null {
  if (s.tokenNoticeShown) return null;
  const t = dict(s.language).tokenNotice;
  const box = el("div", "token-notice");
  box.setAttribute("role", "region");
  box.setAttribute("aria-label", t.text);
  const actions = el("div", "token-notice-actions");
  const ok = button("current", t.ok, h.onAckTokenNotice);
  const settings = button("", t.settings, () => h.onUi({ ...ui, menuOpen: true, helpOpen: false, settingsTab: "display" }));
  actions.append(ok, settings);
  box.append(el("p", "small", t.text), actions);
  return box;
}

/** 書き出しの結果の行。数秒たつと消える（消すのは main.ts） */
function exportResultLine(s: Snapshot, ui: UiState): HTMLElement | null {
  const t = dict(s.language).action;
  const r = ui.exportResult;
  if (r?.status === "saved") return el("div", "export-result muted", t.exported(r.fileName));
  if (r?.status === "busy") return el("div", "export-result muted", t.exportBusy);
  if (r?.status === "failed") return el("div", "export-result warn", t.exportFailed(r.message));
  return null;
}

/** フッターは1行。左に書き出しの結果、右に書き出し、使い方、設定のアイコン。最後に読んだ時刻は上の読み直しのボタンの中に出す。使い方と設定は同時に開かない */
export function footer(s: Snapshot, ui: UiState, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const f = el("footer", "foot");
  const bar = el("div", "foot-bar");
  const download = iconButton("download", ui.exporting ? t.action.exporting : t.action.export, h.onExport);
  download.disabled = ui.exporting;
  const buttons = el("div", "foot-buttons");
  const help = iconButton("help", t.action.help, () => h.onUi({ ...ui, helpOpen: !ui.helpOpen, menuOpen: false }));
  const gear = iconButton("gear", t.action.settings, () => h.onUi({ ...ui, menuOpen: !ui.menuOpen, helpOpen: false }));
  // 開いている画面のボタンは地色で示す（on は塗りつぶしになるので使わない）
  help.classList.toggle("open", ui.helpOpen);
  gear.classList.toggle("open", ui.menuOpen);
  buttons.append(download, help, gear);
  // 左は書き出しの結果（あれば）、右はアイコン。同じ行に並べる
  const left = el("div", "foot-left");
  const result = exportResultLine(s, ui);
  if (result) left.append(result);
  bar.append(left, buttons);
  f.append(bar);
  if (ui.helpOpen) f.append(helpView(s));
  if (ui.menuOpen) f.append(settingsMenu(s, ui, h));
  return f;
}

/** 左右の端のつかみ（つねに置く）。見出しのドラッグ領域より手前に重ねる */
function grips(label: string, h: Handlers): HTMLElement[] {
  return (["West", "East"] as const).map((direction) => {
    const g = el("div", `grip grip-${direction.toLowerCase()}`);
    g.title = label;
    g.addEventListener("mousedown", (e) => {
      if (e.button !== 0) return;
      e.preventDefault();
      h.onResize(direction);
    });
    return g;
  });
}

export function render(root: HTMLElement, s: Snapshot, ui: UiState, h: Handlers): void {
  // 再描画のたびに .panel を作り直すので、そのままだとスクロール位置が失われる。旧要素から読んで新要素へ移す
  const prevScroll = root.querySelector<HTMLElement>(".panel")?.scrollTop ?? 0;
  const t = dict(s.language);
  document.documentElement.lang = s.language;
  const panel = el("div", "panel");
  const quota = quotaSection(s, h);
  panel.append(header(s, h));
  const notice = tokenNotice(s, ui, h);
  if (notice) panel.append(notice);
  if (quota) panel.append(quota);
  // 注記は画面の数字すべてに関わるので、枠のすぐ下に出す
  for (const n of s.notes) panel.append(el("div", "note", t.note[n]));
  // まだログを一度も読み終えていない間は、数字の入っていない欄を並べず、読み込み中の案内を出す
  const loading = !s.usage.scannedAt;
  if (loading) {
    panel.append(loadingNotice(s));
  } else {
    for (const key of SECTION_ORDER) {
      if (s.sections[key]) panel.append(RENDERERS[key](s, ui, h));
    }
  }
  panel.append(footer(s, ui, h));
  root.replaceChildren(panel, ...grips(t.action.resize, h));
  panel.scrollTop = prevScroll;
}
