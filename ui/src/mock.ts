import type {
  ActivityTab,
  BreakdownTab,
  CalendarDay,
  Cur,
  Currency,
  Lang,
  Language,
  Money,
  ModelRoleView,
  PeriodKey,
  PeriodView,
  Periods,
  SessionView,
  Snapshot,
  Theme,
  TokenBar,
  UsageLevel,
  WindowKind,
  WindowView,
} from "./types";
import { ymd } from "./i18n";
import { hourlyPeriod } from "./view";

export type MockState =
  | "normal"
  | "exhaust"
  | "expired"
  | "wsl"
  | "pinned"
  | "unknownPlan"
  | "empty"
  | "behind"
  | "brokenDaily"
  | "fewSessions";

export interface MockOptions {
  language?: Language;
  currency?: Currency;
  width?: number;
  /** 5時間枠、週次枠の使用率 */
  used?: number[];
  activity?: ActivityTab;
  breakdown?: BreakdownTab;
  period?: PeriodKey;
}

const H = 3600_000;
const USD_JPY = 150;
const DAYS: Record<PeriodKey, number> = { "7d": 7, "30d": 30, "90d": 90, "365d": 365 };

/** core の Money::new と同じく、円は usd × レートの数値 */
function money(usd: number): Money {
  return { usd, jpy: usd * USD_JPY };
}

/** Rust 側の resolve_language と resolve_currency の見本。見本では auto の言語を日本語とみなす */
export function mockLocale(language: Language, currency: Currency): { language: Lang; currency: Cur } {
  const lang: Lang = language === "en" ? "en" : "ja";
  return { language: lang, currency: currency === "auto" ? (lang === "ja" ? "jpy" : "usd") : currency };
}

/** core の display_percent と usage_level の見本 */
function windowView(kind: WindowKind, used: number, resetsAt: string, pace: WindowView["pace"]): WindowView {
  const p = Number.isFinite(used) ? Math.min(100, Math.max(0, used)) : 0;
  const level: UsageLevel = p >= 90 ? "critical" : p >= 75 ? "warn" : "normal";
  return { kind, displayPercent: p, level, resetsAt, pace };
}

function addDays(d: Date, n: number): Date {
  return new Date(d.getFullYear(), d.getMonth(), d.getDate() + n);
}

function dayTokens(back: number): number {
  return (((back * 53) % 97) + 1) * 3_000_000;
}

function heatmap(scale: number): number[][] {
  return Array.from({ length: 7 }, (_, day) =>
    Array.from({ length: 24 }, (_, h) =>
      h >= 9 && h <= 23 ? ((day * 7 + h * 13) % 10) * 4_000_000 * scale : h < 2 ? 1_500_000 * scale : 0,
    ),
  );
}

/** 約200日前から今日までの利用。ところどころ使っていない日がある */
function calendar(today: Date, empty: boolean): CalendarDay[] {
  if (empty) return [];
  const days: CalendarDay[] = [];
  for (let back = 200; back >= 0; back--) {
    if (back > 0 && (back * 37) % 11 < 3) continue;
    const tokens = dayTokens(back);
    days.push({ date: ymd(addDays(today, -back)), tokens, cost: money((tokens / 1_000_000) * 0.7), hasUnpriced: false });
  }
  return days;
}

/** core の token_series の見本。7日は1日1本、1年は月の1日で、それ以外は日曜で区切る */
function bars(key: PeriodKey, today: Date, empty: boolean): TokenBar[] {
  const out: TokenBar[] = [];
  for (let back = DAYS[key] - 1; back >= 0; back--) {
    const d = addDays(today, -back);
    const tokens = empty ? 0 : dayTokens(back);
    const last = out[out.length - 1];
    const boundary = key === "7d" || (key === "365d" ? d.getDate() === 1 : d.getDay() === 0);
    if (last && !boundary) {
      last.end = ymd(d);
      last.tokens += tokens;
    } else {
      out.push({ start: ymd(d), end: ymd(d), tokens });
    }
  }
  return out;
}

function roles(scale: number): ModelRoleView[] {
  const base = [
    ["claude-opus-5-5", "Opus 5.5", "main", 144, 610_000_000, 420],
    ["claude-opus-5", "Opus 5", "main", 20, 21_000_000, 180],
    ["claude-sonnet-5", "Sonnet 5", "subagent", 75, 150_000_000, 52],
    ["claude-haiku-4-5-20251001", "Haiku 4.5", "subagent", 12, 9_000_000, 16],
  ] as const;
  const total = base.reduce((a, r) => a + r[5], 0);
  return base.map(([model, label, role, turns, tokens, usd]) => ({
    model,
    label,
    role,
    turns: Math.round(turns * scale),
    tokens: tokens * scale,
    cost: money(usd * scale),
    share: usd / total,
  }));
}

function sessions(now: number, days: number, count: number): SessionView[] {
  const iso = (ms: number) => new Date(ms).toISOString();
  return [0, 5, 26, 50, 70, 300, 900, 1800]
    .filter((hoursAgo) => hoursAgo < days * 24)
    .slice(0, Math.min(5, count))
    .map((hoursAgo, i) => ({
      sessionId: `s${i}`,
      startedAt: iso(now - (hoursAgo + 3) * H),
      lastAt: iso(now - hoursAgo * H),
      leadLabel: i === 2 ? "Fable 5.1" : "Opus 5.5",
      title: i === 1 ? null : ["ウィジェットの設定画面を直す", "画像ツールの読み込みを速くする", null, "ブログ記事の下書き", "音声プラグインの試作"][i],
      cost: money([96, 41, 180, 12, 64][i]),
      hasUnpriced: false,
      subagentShare: [0.22, 0.05, 0.4, 0, 0.12][i],
      turns: [88, 30, 140, 9, 51][i],
      tokens: [42_000_000, 15_000_000, 96_000_000, 3_000_000, 28_000_000][i],
      modelRoles: roles(1).map((r) => ({
        ...r,
        tokens: Math.round(r.tokens / (i + 2)),
        turns: Math.max(1, Math.round(r.turns / (i + 2))),
        cost: r.cost && money(r.cost.usd / (i + 2)),
      })),
    }));
}

function periodView(key: PeriodKey, today: Date, now: number, empty: boolean, sessionCount: number): PeriodView {
  const scale = key === "7d" ? 1 : key === "30d" ? 4 : key === "90d" ? 11 : 40;
  const tokens = bars(key, today, empty);
  return {
    from: ymd(addDays(today, -(DAYS[key] - 1))),
    modelRoles: empty ? [] : roles(scale),
    modelRolesUnpriced: false,
    mix: {
      totalTokens: empty ? 0 : 790_000_000 * scale,
      subagentShare: empty ? 0 : 159 / 790,
      longContextShare: empty ? 0 : 0.85,
    },
    tokenKinds: empty
      ? { input: 0, output: 0, cacheWrite5m: 0, cacheWrite1h: 0, cacheRead: 0 }
      : { input: 2_000_000 * scale, output: 9_000_000 * scale, cacheWrite5m: 40_000_000 * scale, cacheWrite1h: 9_000_000 * scale, cacheRead: 730_000_000 * scale },
    // 見本の単価は入力4、読み出し0.2、書き込み5分5、1時間8（100万トークンあたり）
    cache: empty
      ? { hitRate: 0, grossSaved: money(0), writePremium: money(0), netSaved: money(0), hasUnpriced: false }
      : {
          hitRate: 730 / (2 + 40 + 9 + 730),
          grossSaved: money(730 * 3.8 * scale),
          writePremium: money((40 * 1 + 9 * 4) * scale),
          netSaved: money((730 * 3.8 - 40 - 36) * scale),
          hasUnpriced: false,
        },
    projects: empty
      ? []
      : [
          { name: "usage-widget", tokens: 520_000_000 * scale, cost: money(210 * scale), hasUnpriced: false, lastAt: new Date(now - H).toISOString(), modelRoles: roles(scale * 0.6) },
          { name: "image-tool", tokens: 310_000_000 * scale, cost: money(130 * scale), hasUnpriced: false, lastAt: new Date(now - 30 * H).toISOString(), modelRoles: roles(scale * 0.35) },
          { name: null, tokens: 40_000_000 * scale, cost: money(12 * scale), hasUnpriced: false, lastAt: new Date(now - 5 * H).toISOString(), modelRoles: roles(scale * 0.05) },
        ],
    sessions: empty ? [] : sessions(now, DAYS[key], sessionCount),
    tokens,
    tokenTotal: tokens.reduce((a, b) => a + b.tokens, 0),
  };
}

export function mockSnapshot(state: MockState, theme: Theme, options: MockOptions = {}): Snapshot {
  const now = Date.now();
  const iso = (ms: number) => new Date(ms).toISOString();
  const today = new Date(now);
  const empty = state === "empty";
  const behind = state === "behind";
  const unknownPlan = state === "unknownPlan";
  const sessionCount = state === "fewSessions" ? 2 : 5;
  const languageSetting = options.language ?? "auto";
  const currencySetting = options.currency ?? "auto";
  const used = options.used ?? (state === "exhaust" ? [38, 82] : [38, 59]);
  const weekly =
    state === "exhaust"
      ? { status: "willExhaust" as const, projectedPercent: 140, exhaustAt: iso(now + 30 * H) }
      : { status: "onTrack" as const, projectedPercent: 85 };
  const monthKey = (offset: number) => {
    const d = new Date(today.getFullYear(), today.getMonth() - offset, 1);
    return { month: `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}`, from: ymd(d) };
  };
  const monthUsd = behind ? 12 : 1950;
  const history = [monthUsd, 1420, 1210, 840].map((usd, i) => {
    const k = monthKey(i);
    const partial = i === 3;
    return { month: k.month, from: partial ? `${k.month}-15` : k.from, partial, cost: money(usd), hasUnpriced: false };
  });
  const savedMonths = history.map((h) => ({
    month: h.month,
    from: h.from,
    partial: h.partial,
    saved: money(Math.max(0, h.cost.usd - 20)),
    hasUnpriced: false,
  }));
  const savedTotal = money(savedMonths.reduce((a, m) => a + m.saved.usd, 0));
  const savings = unknownPlan
    ? null
    : behind
      ? { monthly: money(20), diff: money(8), ahead: false }
      : { monthly: money(20), diff: money(1930), ahead: true };
  const period = options.period;
  const periods: Periods = period
    ? { daily: period, hourly: hourlyPeriod(period), breakdown: period, cache: period }
    : { daily: "7d", hourly: "30d", breakdown: "7d", cache: "30d" };
  return {
    plan: unknownPlan ? "Claude Max" : "Claude Pro",
    theme,
    accentColor: "#0078D7",
    ...mockLocale(languageSetting, currencySetting),
    languageSetting,
    currencySetting,
    panelWidth: options.width ?? 440,
    opacity: 1,
    customAccent: null,
    customSub: null,
    customBackground: null,
    logIntervalSecs: 60,
    quotaIntervalSecs: 300,
    sources: [
      { kind: "windows", path: "%USERPROFILE%\\.claude", status: "read" },
      state === "wsl" ? { kind: "wsl", path: "Ubuntu", status: "stopped" } : { kind: "wsl", path: "Ubuntu: ~/.claude", status: "read" },
    ],
    quota: {
      windows: [
        windowView("fiveHour", used[0], iso(now + 2 * H + 19 * 60_000), { status: "onTrack", projectedPercent: 70 }),
        windowView("sevenDay", used[1] ?? 59, iso(now + 68 * H), weekly),
      ],
      fetchedAt: iso(now - 120_000),
      issue: state === "expired" ? "tokenExpired" : null,
      source: "token",
    },
    useLoginToken: true,
    tokenNoticeShown: true,
    showQuota: true,
    usage: {
      daily: [],
      weekTotal: 0,
      retainedTotal: 8_400_000_000,
      modelTurns: [],
      weekCostUsd: 0,
      weekCost: money(0),
      hasUnpriced: false,
      scannedAt: iso(now - 30_000),
    },
    stats: {
      periods: {
        "7d": periodView("7d", today, now, empty, sessionCount),
        "30d": periodView("30d", today, now, empty, sessionCount),
        "90d": periodView("90d", today, now, empty, sessionCount),
        "365d": periodView("365d", today, now, empty, sessionCount),
      },
      heatmaps: { "30d": heatmap(1), "90d": heatmap(3), "365d": heatmap(12) },
      // 3か月の期間の始まりはログより古い（注記が出る）
      logStart: empty ? null : ymd(addDays(today, -60)),
      month: { ...history[0], from: monthKey(0).from, partial: false, savings },
      history,
      savings: unknownPlan
        ? null
        : { months: savedMonths, yearTotal: savedTotal, allTotal: savedTotal, firstMonth: history[history.length - 1].month },
      calendar: calendar(today, empty),
    },
    sections: { activity: true, breakdown: true, cache: true, money: true },
    tabs: { activity: options.activity ?? "daily", breakdown: options.breakdown ?? "models" },
    periods,
    modelSort: { key: "cost", desc: true },
    sessionSort: "recent",
    projectSort: "cost",
    listLimit: 5,
    pinned: state === "pinned",
    alwaysOnTop: true,
    notes: state === "wsl" ? ["wslStopped"] : state === "brokenDaily" ? ["dailyInvalid"] : [],
    generatedAt: iso(now),
  };
}
