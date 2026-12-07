import type { CustomColors } from "./customColors";
import type { Currency, ExportResult, Language, ListSort, ModelSort, Periods, SectionKey, SessionSort, Snapshot, Tabs, Theme } from "./types";

/** 設定メニューのタブ */
export type SettingsTab = "look" | "display" | "data";

/**
 * 描き直しをまたいで保つ、画面だけの状態（設定には保存しない）。
 * exporting は書き出しのダイアログを開いている間、exportResult は直近の書き出しの結果
 */
export type UiState = {
  menuOpen: boolean;
  helpOpen: boolean;
  settingsTab: SettingsTab;
  sessionTab: number;
  projectTab: number;
  exporting: boolean;
  exportResult: ExportResult | null;
};

/** 設定に保存する表示の選択。変えるたびにまとめて Rust 側へ送る */
export type ViewPrefs = { tabs: Tabs; periods: Periods; modelSort: ModelSort; sessionSort: SessionSort; projectSort: ListSort };

export type Handlers = {
  onTheme: (t: Theme) => void;
  onSection: (key: SectionKey, visible: boolean) => void;
  onPin: (pinned: boolean) => void;
  onClose: () => void;
  onQuit: () => void;
  onResetGeometry: () => void;
  onAlwaysOnTop: (on: boolean) => void;
  onUseLoginToken: (on: boolean) => void;
  onShowQuota: (on: boolean) => void;
  onAckTokenNotice: () => void;
  onRefresh: () => void;
  onLanguage: (language: Language) => void;
  onCurrency: (currency: Currency) => void;
  onOpacity: (opacity: number) => void;
  onCustomColors: (colors: CustomColors) => void;
  onIntervals: (logSecs: number, quotaSecs: number) => void;
  onListLimit: (limit: number) => void;
  onExport: () => void;
  onResize: (direction: "West" | "East") => void;
  onView: (view: ViewPrefs) => void;
  onUi: (ui: UiState) => void;
};

export function viewOf(s: Snapshot): ViewPrefs {
  return { tabs: s.tabs, periods: s.periods, modelSort: s.modelSort, sessionSort: s.sessionSort, projectSort: s.projectSort };
}
