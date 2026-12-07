import type { ActivityTab, BreakdownTab, ListSort, Money, PeriodKey, Periods, SessionSort } from "./types";

export const PERIODS: PeriodKey[] = ["7d", "30d", "90d", "365d"];
/** 時間帯のタブで選べる期間 */
export const HOURLY_PERIODS: PeriodKey[] = ["30d", "90d", "365d"];
export const ACTIVITY_TABS: ActivityTab[] = ["daily", "calendar", "hourly"];
export const BREAKDOWN_TABS: BreakdownTab[] = ["models", "sessions", "projects"];

/** 会話とプロジェクトの一覧の並べ方の切り替えの順 */
export const LIST_SORTS: ListSort[] = ["recent", "cost", "tokens"];
/** 会話の並べ方の切り替えの順。サブエージェントの割合の順が最後に加わる */
export const SESSION_SORTS: SessionSort[] = [...LIST_SORTS, "sub"];
/** 一覧の件数の選択肢（1〜20） */
export const LIST_LIMITS: number[] = Array.from({ length: 20 }, (_, i) => i + 1);

/** 時間帯のタブで描く期間。7日は1か月として描く */
export function hourlyPeriod(p: PeriodKey): PeriodKey {
  return p === "7d" ? "30d" : p;
}

/** 1つの欄（またはタブ）の期間だけを変えた Periods。時間帯に7日は入れない */
export function withPeriod(periods: Periods, slot: keyof Periods, p: PeriodKey): Periods {
  const next: Periods = { ...periods, [slot]: p };
  return { ...next, hourly: hourlyPeriod(next.hourly) };
}

/** 使い方の推移の欄の見出しに出す期間の切り替え。稼働マスのタブでは出さない（週数は幅で決まる） */
export function activityPeriodChoice(
  tab: ActivityTab,
  periods: Periods,
): { choices: PeriodKey[]; current: PeriodKey; slot: "daily" | "hourly" } | null {
  if (tab === "calendar") return null;
  if (tab === "hourly") return { choices: HOURLY_PERIODS, current: hourlyPeriod(periods.hourly), slot: "hourly" };
  return { choices: PERIODS, current: periods.daily, slot: "daily" };
}

/** 期間の初日がログの最古の日より前なら、注記に出す日（ログの最古の日）。そうでなければ null */
export function logNoteFrom(periodFrom: string, logStart: string | null): string | null {
  return logStart !== null && periodFrom < logStart ? logStart : null;
}

/** 選んでいる行を、いま出している行の範囲に収める */
export function sessionTabIndex(selected: number, count: number): number {
  const last = Math.max(0, count - 1);
  return Math.min(Math.max(0, selected), last);
}

type Listed = { cost: Money | null; tokens: number; lastAt: string; subagentShare?: number };

/**
 * 同じ値の行の決め方。Rust の候補の選び方と同じにして、上位の境目で選ばれる行をずらさない。
 * 会話は金額順とトークン順でも、同じなら新しい順、それも同じなら会話の id。
 * プロジェクトはどの並べ方でも、同じなら名前（名前なしが先）
 */
export type TieBreak<T> = { id: (r: T) => string | null; recentFirst: boolean };

/** コードポイントの順に比べる（Rust の文字列の比較と同じ。UTF-16 の順とは astral 面で食い違う）。null は先 */
export function compareId(a: string | null, b: string | null): number {
  if (a === b) return 0;
  if (a === null) return -1;
  if (b === null) return 1;
  const x = Array.from(a);
  const y = Array.from(b);
  for (let i = 0; i < Math.min(x.length, y.length); i++) {
    const d = (x[i] as string).codePointAt(0)! - (y[i] as string).codePointAt(0)!;
    if (d !== 0) return d;
  }
  return x.length - y.length;
}

/**
 * 一覧の行を並べ方に従って並べ、先頭の limit 件を返す。金額順は usd の多い順で金額のない行は後ろ、
 * トークン順は多い順、サブ順はサブエージェントの割合の多い順、新しい順は最後の応答の新しい順。同じ値の行は tie の決め方に従う
 */
export function sortedTop<T extends Listed>(rows: T[], sort: SessionSort, limit: number, tie: TieBreak<T>): T[] {
  const key = (r: T): number =>
    sort === "cost"
      ? r.cost
        ? r.cost.usd
        : Number.NEGATIVE_INFINITY
      : sort === "tokens"
        ? r.tokens
        : sort === "sub"
          ? (r.subagentShare ?? 0)
          : Date.parse(r.lastAt);
  const recent = (r: T): number => Date.parse(r.lastAt);
  const cmp = (a: T, b: T): number =>
    key(b) - key(a) || (tie.recentFirst && sort !== "recent" ? recent(b) - recent(a) : 0) || compareId(tie.id(a), tie.id(b));
  return [...rows].sort(cmp).slice(0, Math.max(0, limit));
}

/** 会話の同値の決め方 */
export const SESSION_TIE: TieBreak<{ sessionId: string }> = { id: (r) => r.sessionId, recentFirst: true };
/** プロジェクトの同値の決め方 */
export const PROJECT_TIE: TieBreak<{ name: string | null }> = { id: (r) => r.name, recentFirst: false };
