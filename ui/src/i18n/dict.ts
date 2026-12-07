import type {
  ActivityTab,
  BreakdownTab,
  Currency,
  Language,
  SessionSort,
  LogSource,
  Note,
  PeriodKey,
  QuotaIssue,
  SectionKey,
  Theme,
  WindowKind,
} from "../types";

/** 言語別の辞書。文言と、語順が言語で変わる書式を持つ。数値の丸めは i18n.ts が行う */
export interface Dict {
  /** 日曜から土曜 */
  weekdays: string[];
  /** 9月、Sep */
  monthName: (month: number) => string;
  /** 9/30(水) 21:00、Sep 30 (Wed) 21:00 */
  dateTime: (month: number, day: number, weekday: string, time: string) => string;
  /** 9/28（月）、Sep 28 (Mon) */
  day: (month: number, day: number, weekday: string) => string;
  /** 9/1、Sep 1 */
  monthDay: (month: number, day: number) => string;
  /** 「9/15〜10/3」「Sep 15 – Oct 3」 */
  range: (from: string, to: string) => string;
  title: string;
  currentPlan: (plan: string) => string;
  /** 枠の取得に問題がないときの、見出しの点のツールチップ */
  quotaOk: string;
  /** 項目名が取れないときの表示（会話のモデル、プロジェクト名） */
  unknown: string;
  /** statusline の値の「最終更新 ○分前」 */
  updatedAgo: { justNow: string; minutes: (n: number) => string; hours: (n: number) => string; days: (n: number) => string };
  /** 初回のお知らせ（ログイン情報を読むことの説明） */
  tokenNotice: { text: string; ok: string; settings: string };
  /** ログイン情報の読み取りがオフで statusLine も未登録のときの、枠の欄の代わり */
  quotaOff: { text: string; hide: string; enable: string };
  lastRead: (time: string) => string;
  lastReadBoth: (log: string, quota: string) => string;
  windowLabel: Record<WindowKind, string>;
  sources: { head: string; merged: string; kind: Record<LogSource["kind"], string>; status: Record<LogSource["status"], string> };
  issue: Record<QuotaIssue, string>;
  note: Record<Note, string>;
  section: Record<SectionKey, string>;
  themeName: Record<Theme, string>;
  languageName: Record<Language, string>;
  currencyName: Record<Currency, string>;
  menu: { theme: string; sections: string; language: string; currency: string; tabs: Record<"look" | "display" | "data", string>; alwaysOnTop: string; opacity: (p: number) => string; custom: string; accent: string; sub: string; background: string; accentHint: string; subHint: string; logs: string; logsHint: string; limits: string; limitsHint: string; every: (secs: number) => string; resetColors: string; useLoginToken: string; useLoginTokenHint: string; showQuota: string; resetGeometry: string; resetGeometryHint: string; quit: string; quitHint: string };
  /** アイコンの aria-label と title */
  action: { refresh: string; pin: string; unpin: string; close: string; settings: string; resize: string; help: string; export: string; exporting: string; exported: (file: string) => string; exportFailed: (message: string) => string; exportBusy: string };
  /** 使い方の画面。見出しと短い行の組。自動更新の間隔（「1分ごと」の形）は設定の値を受け取る */
  help: (logEvery: string, quotaEvery: string) => { head: string; items: { head: string; lines: string[] }[] };
  /** 75% 使用済み、75% used */
  used: (percent: number) => string;
  resetSoon: string;
  duration: (days: number, hours: number, minutes: number) => string;
  resetFive: (left: string, time: string) => string;
  resetLater: (when: string, left: string) => string;
  paceOk: string;
  paceReached: string;
  paceExhaust: (month: number, day: number, time: string) => string;
  scanning: string;
  /** 初回の読み込み中に出す案内。text は主な一文、note は補足 */
  loading: { text: string; note: string };
  noUsage: string;
  /** 期間の切り替えのボタンの文字 */
  period: Record<PeriodKey, string>;
  /** 期間の切り替えの aria-label */
  periodLabel: string;
  /** ログのある 8/15 以降の分 */
  logFrom: (date: string) => string;
  activity: {
    tab: Record<ActivityTab, string>;
    unit: string;
    total: (tokens: string) => string;
    /** 週の棒の下の日付「9/21〜」 */
    weekFrom: (date: string) => string;
  };
  breakdown: { tab: Record<BreakdownTab, string>; longContext: (percent: string) => string; /** 一覧で選んだ行の下の表の見出し（「1 の内訳」） */ of: (n: number) => string };
  /** 会話とプロジェクトの一覧の並べ方の切り替え（label は aria-label） */
  listSort: { label: string; key: Record<SessionSort, string> };
  listLimit: { label: string; option: (n: number) => string };
  models: {
    model: string;
    tokens: string;
    cost: string;
    share: string;
    /** 割合の列の見出しのツールチップ */
    shareHint: string;
    turns: string;
    notPriced: string;
    main: string;
    subagent: string;
    mainHint: string;
    subHint: string;
    /** 並べ替えの見出しの aria-label */
    sortBy: (column: string) => string;
  };
  sessions: { tabLabel: string; untitled: string; subShare: (p: string) => string; subShareHint: string };
  money: {
    head: (from: string) => string;
    partlyUnpriced: string;
    api: string;
    monthlyFee: (plan: string) => string;
    planFallback: string;
    excludes: string;
    /** 月額に届かない月の節約額（0円）のツールチップ。amount は足りない金額 */
    shortfall: (amount: string) => string;
    history: string;
    historyApi: string;
    from: (date: string) => string;
    /** 月ごとの棒の下の合計。from は表示している最も古い月 */
    sumSince: (from: string) => string;
    net: string;
    unpricedNote: string;
    allTotal: (from: string) => string;
  };
  cache: {
    hitRate: string;
    hitRateHint: string;
    tokens: (read: string, write: string) => string;
    saved: string;
    premium: string;
    net: string;
    formula: string;
  };
  heatmap: { cell: (weekday: string, hour: number, tokens: string) => string };
  calendar: { range: (weeks: number) => string; noUsage: string };
}
