import "./themes/base.css";
import "./themes/terracotta.css";
import "./themes/system.css";
import "./themes/graphite.css";
import "./themes/neon.css";
import "./themes/amethyst.css";
import type { Snapshot } from "./types";
import {
  fitWindowToContent,
  loadInitial,
  onResizeEnd,
  refresh,
  setAlwaysOnTop,
  setUseLoginToken,
  setShowQuota,
  ackTokenNotice,
  setCurrency,
  setLanguage,
  setOpacity,
  setCustomColors,
  setRefreshIntervals,
  setListLimit,
  exportStats,
  setPinned,
  hidePanel,
  quitApp,
  resetPanelGeometry,
  setSection,
  setTheme,
  setViewPrefs,
  startResize,
  subscribe,
} from "./api";
import type { Handlers, UiState } from "./handlers";
import { render } from "./render";
import { applyCustomColors } from "./customColors";
import { measuredWeekCount } from "./calendar";

const root = document.getElementById("app") as HTMLElement;
const params = new URLSearchParams(location.search);
let ui: UiState = { menuOpen: params.get("menu") === "open", helpOpen: params.get("help") === "open", settingsTab: (["look", "display", "data"].includes(params.get("tab") ?? "") ? params.get("tab") : "look") as UiState["settingsTab"], sessionTab: 0, projectTab: 0, exporting: false, exportResult: null };
const EXPORT_RESULT_MS = 6000;
let last: Snapshot | null = null;

const handlers: Handlers = {
  onTheme: (t) => void setTheme(t),
  onSection: (key, visible) => void setSection(key, visible),
  onPin: (pinned) => void setPinned(pinned),
  onClose: () => void hidePanel(),
  onQuit: () => void quitApp(),
  onResetGeometry: () => void resetPanelGeometry(),
  onAlwaysOnTop: (on) => void setAlwaysOnTop(on),
  onUseLoginToken: (on) => void setUseLoginToken(on),
  onShowQuota: (on) => void setShowQuota(on),
  onAckTokenNotice: () => void ackTokenNotice(),
  onRefresh: () => void refresh(),
  onLanguage: (language) => void setLanguage(language),
  onCurrency: (currency) => void setCurrency(currency),
  onOpacity: (opacity) => void setOpacity(opacity),
  onCustomColors: (colors) => void setCustomColors(colors),
  onIntervals: (logSecs, quotaSecs) => void setRefreshIntervals(logSecs, quotaSecs),
  onListLimit: (limit) => void setListLimit(limit),
  onExport: () => {
    if (ui.exporting) return;
    handlers.onUi({ ...ui, exporting: true, exportResult: null });
    void exportStats().then((exportResult) => {
      handlers.onUi({ ...ui, exporting: false, exportResult });
      // 結果の行は数秒だけ出す。その間に次の書き出しの結果に変わっていたら消さない
      setTimeout(() => {
        if (ui.exportResult === exportResult) handlers.onUi({ ...ui, exportResult: null });
      }, EXPORT_RESULT_MS);
    });
  },
  onResize: (direction) => void startResize(direction),
  onView: (view) => void setViewPrefs(view),
  onUi: (next) => {
    ui = next;
    if (last) show(last);
  },
};

function show(s: Snapshot): void {
  last = s;
  void draw(s, false);
}

/**
 * 描画してから高さと幅を合わせる。合わせた後の実測幅で稼働マスの週数が変わっていたら、
 * ループを防ぐため一度だけ描き直す（isRetry のときは再判定しない）
 */
async function draw(s: Snapshot, isRetry: boolean): Promise<void> {
  document.documentElement.dataset.theme = s.theme;
  document.documentElement.style.setProperty("--opacity", String(s.opacity));
  applyCustomColors(document.documentElement, { accent: s.customAccent, sub: s.customSub, background: s.customBackground });
  if (s.accentColor) document.documentElement.style.setProperty("--os-accent", s.accentColor);
  render(root, s, ui, handlers);
  // fitWindowToContent はサイズとクラスを変えるので、その完了後にもう一度スクロール位置を当て直す
  const scrollTop = root.querySelector<HTMLElement>(".panel")?.scrollTop ?? 0;
  await fitWindowToContent();
  const panel = root.querySelector<HTMLElement>(".panel");
  if (panel) panel.scrollTop = scrollTop;
  if (isRetry || last !== s) return;
  const cal = panel?.querySelector<HTMLElement>(".calendar[data-weeks]");
  if (!cal) return;
  const rendered = Number(cal.dataset.weeks);
  if (measuredWeekCount(s.panelWidth) !== rendered) {
    await draw(s, true);
  }
}

void loadInitial().then(show);
void subscribe(show);
// ドラッグが終わったら、通常の描画とフィットの経路を一度だけ呼び直す（ドラッグ中は呼ばない）
onResizeEnd(() => {
  if (last) void draw(last, false);
});
// 取りこぼしの保険。ドラッグを窓の外で離すと終わりの合図が届かず、高さが合わないまま残るため、
// 大きさの変化が止まってから描き直して合わせる（fit 自身の変更では大きさが変わらないので繰り返さない）
let resizeTimer: number | undefined;
window.addEventListener("resize", () => {
  window.clearTimeout(resizeTimer);
  resizeTimer = window.setTimeout(() => {
    if (last) void draw(last, false);
  }, 600);
});
