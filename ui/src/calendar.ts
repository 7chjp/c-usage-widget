import type { CalendarDay } from "./types";
import { parseYmd, ymd } from "./i18n";

export const CELL = 12;
export const GAP = 2;
/** パネルの左右の余白の合計 */
export const SIDE_PADDING = 36;
/** 曜日の名前の列 */
export const LABEL_COLUMN = 22;
export const MIN_WEEKS = 5;
export const MAX_WEEKS = 53;

export type Level = 0 | 1 | 2 | 3 | 4;

/** 使える幅 = panelWidth − 36 − 22。マス12px、間2pxで floor((使える幅 + 2) / 14) 週を、5〜53に丸める */
export function weekCount(panelWidth: number): number {
  return weeksFromInnerWidth(panelWidth - SIDE_PADDING);
}

/**
 * `.panel` の実寸（左右のパディング36pxを引いた内側の幅）から週数を決める。
 * weekCount と同じ式だが、左右パディングはすでに引かれている前提で曜日の名前の列だけを引く。
 * スクロールバーが出て内側が狭くなった実測値でも正しく丸められる
 */
export function weeksFromInnerWidth(innerWidth: number): number {
  const usable = innerWidth - LABEL_COLUMN;
  const weeks = Math.floor((usable + GAP) / (CELL + GAP));
  return Math.min(MAX_WEEKS, Math.max(MIN_WEEKS, weeks));
}

/** 表示中の `.panel` があればその実測幅から、なければ設定の panelWidth から週数を決める */
export function measuredWeekCount(panelWidth: number): number {
  const panel = document.querySelector<HTMLElement>(".panel");
  if (!panel) return weekCount(panelWidth);
  return weeksFromInnerWidth(panel.clientWidth - SIDE_PADDING);
}

/**
 * 表示範囲の利用ありの日のトークン量から、段階を決める関数を作る。
 * 4日以上なら小さい順に並べ、k = 1、2、3 について ceil(k × n / 4) 番目を境界にする（補間しない）。
 * 3日以下なら最大値に対する比率で ceil(4 × 値 ÷ 最大値) 段階。利用がない日は0段階
 */
export function makeLeveler(values: number[]): (tokens: number) => Level {
  const sorted = values.filter((v) => v > 0).sort((a, b) => a - b);
  const n = sorted.length;
  if (n === 0) return () => 0;
  if (n <= 3) {
    const max = sorted[n - 1];
    return (v) => (v <= 0 ? 0 : (Math.min(4, Math.max(1, Math.ceil((4 * v) / max))) as Level));
  }
  const [q1, q2, q3] = [1, 2, 3].map((k) => sorted[Math.ceil((k * n) / 4) - 1]);
  return (v) => (v <= 0 ? 0 : v <= q1 ? 1 : v <= q2 ? 2 : v <= q3 ? 3 : 4);
}

export interface CalendarCell {
  date: string;
  /** 利用がなかった日と、今日より先の日は null */
  day: CalendarDay | null;
  level: Level;
  today: boolean;
  future: boolean;
}

export interface CalendarGrid {
  /** 左の週から順に、各週は日曜から土曜の7マス */
  columns: CalendarCell[][];
  /** その月の1日を含む列（今日より先の1日は除く） */
  monthLabels: { column: number; month: number }[];
}

/** today は現地の暦日 "2026-09-28"。右端の列が今日を含む週になる */
export function calendarGrid(days: CalendarDay[], today: string, weeks: number): CalendarGrid {
  const byDate = new Map(days.map((d) => [d.date, d]));
  const end = parseYmd(today);
  const firstSunday = new Date(end.getFullYear(), end.getMonth(), end.getDate() - end.getDay() - 7 * (weeks - 1));
  const monthLabels: { column: number; month: number }[] = [];
  const inRange: number[] = [];
  const raw: Omit<CalendarCell, "level">[][] = [];
  for (let c = 0; c < weeks; c++) {
    const column: Omit<CalendarCell, "level">[] = [];
    for (let r = 0; r < 7; r++) {
      const d = new Date(firstSunday.getFullYear(), firstSunday.getMonth(), firstSunday.getDate() + c * 7 + r);
      const date = ymd(d);
      const future = date > today;
      const found = future ? null : (byDate.get(date) ?? null);
      if (found) inRange.push(found.tokens);
      if (d.getDate() === 1 && !future) monthLabels.push({ column: c, month: d.getMonth() + 1 });
      column.push({ date, day: found, today: date === today, future });
    }
    raw.push(column);
  }
  const level = makeLeveler(inRange);
  return {
    columns: raw.map((column) => column.map((cell) => ({ ...cell, level: level(cell.day?.tokens ?? 0) }))),
    monthLabels,
  };
}
