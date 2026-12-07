import type { CustomColors } from "./customColors";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { ActivityTab, BreakdownTab, Currency, ExportResult, Language, PanelLayout, PeriodKey, SectionKey, Snapshot, Theme } from "./types";
import type { ViewPrefs } from "./handlers";
import { mockLocale, mockSnapshot, type MockState } from "./mock";

const inTauri = "__TAURI_INTERNALS__" in window;

// Tauri の外（見本表示）では、操作を手元の見本に反映して描き直す
let mockCurrent: Snapshot | null = null;
let mockListener: ((s: Snapshot) => void) | null = null;

function mockUpdate(f: (s: Snapshot) => Snapshot): void {
  if (!mockCurrent) return;
  mockCurrent = f(mockCurrent);
  mockListener?.(mockCurrent);
}

function params(): URLSearchParams {
  return new URLSearchParams(location.search);
}

async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  const { invoke } = await import("@tauri-apps/api/core");
  return invoke<T>(cmd, args);
}

export async function loadInitial(): Promise<Snapshot> {
  if (!inTauri) {
    const p = params();
    const used = p.get("used");
    mockCurrent = mockSnapshot((p.get("state") ?? "normal") as MockState, (p.get("theme") ?? "system") as Theme, {
      language: (p.get("lang") ?? "auto") as Language,
      currency: (p.get("cur") ?? "auto") as Currency,
      width: Number(p.get("width") ?? 440),
      used: used ? used.split(",").map(Number) : undefined,
      activity: (p.get("activity") ?? undefined) as ActivityTab | undefined,
      breakdown: (p.get("breakdown") ?? undefined) as BreakdownTab | undefined,
      period: (p.get("period") ?? undefined) as PeriodKey | undefined,
    });
    // ?hide=cache,money で、その欄を隠した画面（表示する欄を絞った写真用）
    const hide = (p.get("hide") ?? "").split(",");
    mockCurrent = {
      ...mockCurrent,
      sections: Object.fromEntries(Object.entries(mockCurrent.sections).map(([k, v]) => [k, v && !hide.includes(k)])) as typeof mockCurrent.sections,
    };
    // ?loading=1 で、ログを読み終える前の画面を確かめる
    if (p.get("loading") === "1") mockCurrent = { ...mockCurrent, usage: { ...mockCurrent.usage, scannedAt: null } };
    return mockCurrent;
  }
  return call<Snapshot>("get_snapshot");
}

export async function subscribe(cb: (s: Snapshot) => void): Promise<void> {
  if (!inTauri) {
    mockListener = cb;
    return;
  }
  const { listen } = await import("@tauri-apps/api/event");
  await listen<Snapshot>("snapshot", (e) => cb(e.payload));
}

export async function setTheme(theme: Theme): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, theme }));
  await call("set_theme", { theme });
}

export async function setSection(key: SectionKey, visible: boolean): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, sections: { ...s.sections, [key]: visible } }));
  await call("set_section", { key, visible });
}

/** タブ、期間、並べ替えをまとめて保存する（Rust 側で時間帯の7日を1か月に直す） */
export async function setViewPrefs(view: ViewPrefs): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, ...view }));
  await call("set_view_prefs", {
    tabs: view.tabs,
    periods: view.periods,
    modelSort: view.modelSort,
    sessionSort: view.sessionSort,
    projectSort: view.projectSort,
  });
}

/** 会話とプロジェクトの一覧の件数を保存する（Rust 側で 1〜20 に収める） */
export async function setListLimit(limit: number): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, listLimit: limit }));
  await call("set_list_limit", { limit });
}

export async function setPinned(pinned: boolean): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, pinned }));
  await call("set_pinned", { pinned });
}

/** パネルをトレイに隠す（アプリは終了しない）。ブラウザの見本では何もしない */
export async function hidePanel(): Promise<void> {
  if (!inTauri) return;
  await call("hide_panel");
}

/** アプリを終了する（トレイのアイコンも消える）。ブラウザの見本では何もしない */
export async function quitApp(): Promise<void> {
  if (!inTauri) return;
  await call("quit_app");
}

/** パネルの位置と幅を初期に戻す（トレイの横に開き直す）。ブラウザの見本では何もしない */
export async function resetPanelGeometry(): Promise<void> {
  if (!inTauri) return;
  await call("reset_panel_geometry");
}

export async function setAlwaysOnTop(on: boolean): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, alwaysOnTop: on }));
  await call("set_always_on_top", { on });
}

export async function setShowQuota(on: boolean): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, showQuota: on }));
  await call("set_show_quota", { on });
}

export async function setUseLoginToken(on: boolean): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, useLoginToken: on }));
  await call("set_use_login_token", { on });
}

export async function ackTokenNotice(): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, tokenNoticeShown: true }));
  await call("ack_token_notice");
}

export async function setCustomColors(c: CustomColors): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, customAccent: c.accent, customSub: c.sub, customBackground: c.background }));
  await call("set_custom_colors", { accent: c.accent, sub: c.sub, background: c.background });
}

export async function setRefreshIntervals(logSecs: number, quotaSecs: number): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, logIntervalSecs: logSecs, quotaIntervalSecs: quotaSecs }));
  await call("set_refresh_intervals", { logSecs, quotaSecs });
}

export async function setOpacity(opacity: number): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, opacity }));
  await call("set_opacity", { opacity });
}

export async function setLanguage(language: Language): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, ...mockLocale(language, s.currencySetting), languageSetting: language }));
  await call("set_language", { language });
}

export async function setCurrency(currency: Currency): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, currency: mockLocale(s.languageSetting, currency).currency, currencySetting: currency }));
  await call("set_currency", { currency });
}

/** 統計を JSON と Markdown に書き出す。保存の場所は Rust 側が開くダイアログで選ぶ */
export async function exportStats(): Promise<ExportResult> {
  if (!inTauri) return { status: "saved", fileName: "c-usage-widget.json" };
  try {
    return await call<ExportResult>("export_stats");
  } catch (e) {
    return { status: "failed", message: String(e) };
  }
}

export async function refresh(): Promise<void> {
  if (!inTauri) return mockUpdate((s) => ({ ...s, generatedAt: new Date().toISOString() }));
  await call("refresh");
}

export async function fitWindowToContent(): Promise<void> {
  if (!inTauri) return;
  const panel = document.querySelector<HTMLElement>(".panel");
  if (!panel) return;
  // .panel の高さではなく内容の高さ（scrollHeight）に枠線を足して測る。上限で抑えた後も正しく測れる
  const border = panel.offsetHeight - panel.clientHeight;
  const contentHeight = Math.ceil(panel.scrollHeight + border);
  let layout = await call<PanelLayout>("fit_panel", { contentHeight, extraWidth: 0 });
  document.documentElement.classList.toggle("scroll", layout.scroll);
  await new Promise((r) => requestAnimationFrame(() => r(null)));
  // ウィンドウの枠の分だけ内側が狭くなる環境（アクリル、リサイズ可能にしたとき）では、幅と高さの両方にその分を足して合わせ直す
  const widthDeficit = layout.width - window.innerWidth;
  const heightDeficit = layout.height - window.innerHeight;
  if (widthDeficit > 0 || heightDeficit > 0) {
    layout = await call<PanelLayout>("fit_panel", {
      contentHeight: contentHeight + Math.max(0, heightDeficit),
      extraWidth: Math.max(0, widthDeficit),
    });
    document.documentElement.classList.toggle("scroll", layout.scroll);
  }
}

let resizeEndListener: (() => void) | null = null;

/**
 * ドラッグが終わったときに一度だけ呼ばれるコールバックを登録する（通常の描画とフィットの経路を
 * 呼び直すのは呼び出し側の役目）。startResize が新しいドラッグを始めるたびに前の登録を置き換える
 */
export function onResizeEnd(cb: () => void): void {
  resizeEndListener = cb;
}

/**
 * ドラッグ中の最初の「ボタンを離した状態の mousemove」、またはそれより先に来るウィンドウの
 * focus を、ドラッグが終わった合図とみなす。ドラッグの最中は何もしない（描き直さない）
 */
function armResizeEndDetection(): void {
  const onMove = (e: MouseEvent): void => {
    if (e.buttons === 0) end();
  };
  const onFocus = (): void => end();
  const end = (): void => {
    window.removeEventListener("mousemove", onMove);
    window.removeEventListener("focus", onFocus);
    resizeEndListener?.();
  };
  window.addEventListener("mousemove", onMove);
  window.addEventListener("focus", onFocus);
}

/** ピン留め中のつかみを押したとき。OS のリサイズをすぐに始める（静的 import で取りこぼしを防ぐ） */
export async function startResize(direction: "West" | "East"): Promise<void> {
  if (!inTauri) return;
  await getCurrentWindow().startResizeDragging(direction);
  armResizeEndDetection();
}
