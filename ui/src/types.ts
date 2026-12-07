export type WindowKind = "fiveHour" | "sevenDay" | "sevenDayOpus" | "sevenDaySonnet";
/** 配色。背景の透け具合は opacity で別に選ぶ */
export type Theme = "system" | "terracotta" | "graphite" | "neon" | "amethyst";
/** 判定済みの言語と通貨（Rust 側で auto を解決した値） */
export type Lang = "ja" | "en";
export type Cur = "jpy" | "usd";
/** 設定の値 */
export type Language = "auto" | Lang;
export type Currency = "auto" | Cur;
export type Pace =
  | { status: "tooEarly" }
  | { status: "onTrack"; projectedPercent: number }
  | { status: "willExhaust"; projectedPercent: number; exhaustAt: string };
/** 使用率の色の段階。core の quota::usage_level が決める */
export type UsageLevel = "normal" | "warn" | "critical";
export interface WindowView {
  kind: WindowKind;
  /** 表示用の使用率（0〜100）。数字、バー、リング、ブロック数はすべてこの値を使う */
  displayPercent: number;
  level: UsageLevel;
  /** リセットの時刻。まだ使っていない枠では分からず null（リセットの文言を出さない） */
  resetsAt: string | null;
  pace: Pace;
}
export type QuotaIssue =
  | "tokenExpired"
  | "networkError"
  | "unexpectedResponse"
  | "noCredentials"
  | "rateLimited"
  | "forbidden"
  | "noStatuslineData";

/** 枠の数字の取得元。statusline は Claude Code の statusLine が残した値 */
export type QuotaSource = "none" | "token" | "statusline";
export interface QuotaView {
  windows: WindowView[];
  fetchedAt: string | null;
  issue: QuotaIssue | null;
  source: QuotaSource;
}
export interface DailyTokens {
  date: string;
  tokens: number;
}
export interface ModelTurnView {
  model: string;
  label: string;
  turns: number;
}
/** 米ドルと、usd × usdJpy の円（丸めない）。文字列は i18n.ts が作る */
export interface Money {
  usd: number;
  jpy: number;
}
export interface UsageView {
  daily: DailyTokens[];
  weekTotal: number;
  retainedTotal: number;
  modelTurns: ModelTurnView[];
  weekCostUsd: number;
  weekCost: Money;
  hasUnpriced: boolean;
  scannedAt: string | null;
}
export type Role = "main" | "subagent";
export interface ModelRoleView {
  model: string;
  label: string;
  role: Role;
  turns: number;
  tokens: number;
  cost: Money | null;
  share: number | null;
  /** 種類ごとのトークン量。期間のモデル×役割の行だけにあり、会話とプロジェクトの中の行にはない */
  kinds?: TokenCounts;
}
/** 種類ごとのトークン量 */
export interface TokenCounts {
  input: number;
  output: number;
  cacheWrite5m: number;
  cacheWrite1h: number;
  cacheRead: number;
}
export interface MixView {
  totalTokens: number;
  subagentShare: number;
  longContextShare: number;
}
export interface ProjectView {
  name: string | null;
  tokens: number;
  cost: Money;
  hasUnpriced: boolean;
  /** 期間内の最後の応答の時刻 */
  lastAt: string;
  modelRoles: ModelRoleView[];
}
export interface SessionView {
  sessionId: string;
  startedAt: string;
  lastAt: string;
  leadLabel: string | null;
  cost: Money;
  hasUnpriced: boolean;
  subagentShare: number;
  turns: number;
  /** その会話のログに残る全応答のトークン量 */
  tokens: number;
  /** その会話のログに残る全応答のモデル×役割 */
  modelRoles: ModelRoleView[];
  /** 会話の題名（利用者が付けたもの、なければ Claude Code が自動で付けたもの） */
  title: string | null;
}
export type PeriodKey = "7d" | "30d" | "90d" | "365d";
/** トークングラフの1本。start から end まで（両端を含む）の合計 */
export interface TokenBar {
  start: string;
  end: string;
  tokens: number;
}
/** 期間のキャッシュ。金額は米ドルと円 */
export interface CacheView {
  /** 0〜1。キャッシュ読み出し ÷ （入力 + 書き込み + 読み出し） */
  hitRate: number;
  /** 読み出しで浮いた分 */
  grossSaved: Money;
  /** 書き込みの割増（入力単価より高い分） */
  writePremium: Money;
  /** 差し引き。負なら割増のほうが大きい */
  netSaved: Money;
  hasUnpriced: boolean;
}
export interface PeriodView {
  /** 期間の初日 "2026-08-30" */
  from: string;
  modelRoles: ModelRoleView[];
  modelRolesUnpriced: boolean;
  mix: MixView;
  tokenKinds: TokenCounts;
  cache: CacheView;
  projects: ProjectView[];
  sessions: SessionView[];
  tokens: TokenBar[];
  tokenTotal: number;
}
export interface MonthView {
  month: string;
  from: string;
  partial: boolean;
  cost: Money;
  hasUnpriced: boolean;
}
export interface Savings {
  monthly: Money;
  diff: Money;
  ahead: boolean;
}
export interface CurrentMonthView extends MonthView {
  savings: Savings | null;
}
/** 稼働マスの1日分。利用があった日だけが来る */
export interface CalendarDay {
  date: string;
  tokens: number;
  cost: Money;
  hasUnpriced: boolean;
}
export interface MonthSavingsView {
  month: string;
  from: string;
  partial: boolean;
  saved: Money;
  hasUnpriced: boolean;
}
export interface SavingsHistoryView {
  /** 今月を先頭に新しい順、最大12か月 */
  months: MonthSavingsView[];
  yearTotal: Money;
  allTotal: Money;
  /** monthly.json にある最も古い月 "2026-08" */
  firstMonth: string;
}
export interface StatsView {
  periods: Record<PeriodKey, PeriodView>;
  /** 30d、90d、365d だけがある。[曜日（0が日曜）][時] のトークン量 */
  heatmaps: Partial<Record<PeriodKey, number[][]>>;
  /** ログに残る最も古い応答の日 "2026-08-15"。ログがなければ null */
  logStart: string | null;
  month: CurrentMonthView;
  history: MonthView[];
  /** 月額が分からないプランでは null */
  savings: SavingsHistoryView | null;
  /** 今日を含む371日のうち利用があった日。古い順 */
  calendar: CalendarDay[];
}
export type SectionKey = "activity" | "breakdown" | "cache" | "money";
export type ActivityTab = "daily" | "calendar" | "hourly";
export type BreakdownTab = "models" | "projects" | "sessions";
export interface Tabs {
  activity: ActivityTab;
  breakdown: BreakdownTab;
}
export interface Periods {
  daily: PeriodKey;
  /** 30d、90d、365d のどれか */
  hourly: PeriodKey;
  breakdown: PeriodKey;
  cache: PeriodKey;
}
export type SortKey = "model" | "tokens" | "cost" | "share" | "turns";
export interface ModelSort {
  key: SortKey;
  desc: boolean;
}
/** 会話とプロジェクトの一覧の並べ方 */
export type ListSort = "recent" | "cost" | "tokens";
/** 会話の並べ方。プロジェクトの並べ方に、サブエージェントの割合の多い順が加わる */
export type SessionSort = ListSort | "sub";
export type Note = "wslStopped" | "configInvalid" | "monthlyInvalid" | "dailyInvalid";
export interface Snapshot {
  plan: string | null;
  theme: Theme;
  accentColor: string | null;
  language: Lang;
  currency: Cur;
  languageSetting: Language;
  currencySetting: Currency;
  /** パネルの幅（論理 px、260〜600） */
  panelWidth: number;
  /** パネルの背景の不透明度（0.4〜1.0） */
  opacity: number;
  /** 差し替えたグラフ、強調、背景の色（"#rrggbb"）。null なら配色のまま */
  customAccent: string | null;
  customSub: string | null;
  customBackground: string | null;
  /** ログと枠を読み直す間隔（秒） */
  logIntervalSecs: number;
  quotaIntervalSecs: number;
  /** 読んでいるログの場所。設定画面に出す */
  sources: LogSource[];
  quota: QuotaView;
  /** ログイン情報を読んで枠を取る設定か。初回のお知らせを見せたか */
  useLoginToken: boolean;
  tokenNoticeShown: boolean;
  /** 枠の欄を出す設定か */
  showQuota: boolean;
  usage: UsageView;
  stats: StatsView;
  sections: Record<SectionKey, boolean>;
  tabs: Tabs;
  periods: Periods;
  modelSort: ModelSort;
  sessionSort: SessionSort;
  projectSort: ListSort;
  /** 会話とプロジェクトの一覧に出す件数（1〜20） */
  listLimit: number;
  pinned: boolean;
  alwaysOnTop: boolean;
  notes: Note[];
  generatedAt: string;
}
export interface PanelLayout {
  /** 論理 px。設定の panelWidth をモニタの上限で抑えたもの */
  width: number;
  height: number;
  scroll: boolean;
}

/** 統計の書き出しの結果（Rust の export_stats が返す） */
export type ExportResult =
  | { status: "saved"; fileName: string }
  | { status: "cancelled" }
  | { status: "busy" }
  | { status: "failed"; message: string };

/** ログを読んでいる場所（設定画面の下に出す） */
export interface LogSource {
  kind: "windows" | "wsl" | "extra";
  /** .claude のフォルダ。WSL が止まっているときは空 */
  path: string;
  status: "read" | "missing" | "stopped";
}
