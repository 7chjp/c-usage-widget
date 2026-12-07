import { describe, expect, test } from "bun:test";
import { calendarGrid, makeLeveler, weekCount, weeksFromInnerWidth } from "./calendar";
import type { CalendarDay } from "./types";

function day(date: string, tokens: number): CalendarDay {
  return { date, tokens, cost: { usd: tokens / 1e6, jpy: (tokens / 1e6) * 150 }, hasUnpriced: false };
}

describe("表示する週数", () => {
  test.each([
    [300, 17],
    [600, 38],
    [1000, 53],
    [100, 5],
  ])("幅 %p px は %p 週", (width, weeks) => {
    expect(weekCount(width)).toBe(weeks);
  });
});

describe("実測した内側の幅からの週数", () => {
  test.each([
    [262, 17], // panelWidth 300（36px パディングを引いた内側の幅）と同じ結果
    [245, 16], // スクロールバー分だけ内側が狭くなった場合
  ])("内側の幅 %p px は %p 週", (inner, weeks) => {
    expect(weeksFromInnerWidth(inner)).toBe(weeks);
  });
});

describe("濃さ", () => {
  test("利用ありが8日（1〜8M）なら境界は 2M、4M、6M", () => {
    const level = makeLeveler([1, 2, 3, 4, 5, 6, 7, 8].map((m) => m * 1e6));
    expect([1, 2, 3, 4, 5, 6, 7, 8].map((m) => level(m * 1e6))).toEqual([1, 1, 2, 2, 3, 3, 4, 4]);
    expect(level(0)).toBe(0);
  });

  test("利用ありが3日以下なら最大値に対する比率", () => {
    const level = makeLeveler([2e6, 8e6]);
    expect(level(2e6)).toBe(1);
    expect(level(8e6)).toBe(4);
    expect(level(0)).toBe(0);
  });

  test("empty_and_single_day_levels: 利用なしは全マス0段階、1日だけならその日が4段階", () => {
    const none = calendarGrid([], "2026-09-28", 17);
    expect(none.columns.flat().every((c) => c.level === 0)).toBe(true);
    const one = calendarGrid([day("2026-09-27", 5e6)], "2026-09-28", 17);
    const levels = one.columns.flat().map((c) => c.level);
    expect(levels.filter((l) => l === 4).length).toBe(1);
    expect(levels.every((l) => Number.isInteger(l) && l >= 0 && l <= 4)).toBe(true);
  });
});

describe("並び", () => {
  // 2026-09-28 は月曜。17週の左端は 2026-06-07（日曜）
  const days = [1, 2, 3, 4, 5, 6, 7, 8].map((m) => day(`2026-09-${String(10 + m).padStart(2, "0")}`, m * 1e6));

  test("縦が日曜から土曜、右端の列に今日、今日より先は future", () => {
    const g = calendarGrid(days, "2026-09-28", 17);
    expect(g.columns.length).toBe(17);
    expect(g.columns.every((c) => c.length === 7)).toBe(true);
    expect(g.columns[0][0].date).toBe("2026-06-07");
    expect(g.columns[16][0].date).toBe("2026-09-27");
    expect(g.columns[16][1]).toMatchObject({ date: "2026-09-28", today: true, future: false });
    expect(g.columns[16][2]).toMatchObject({ date: "2026-09-29", future: true, day: null, level: 0 });
  });

  test("月の目盛りはその月の1日を含む列。今日より先の1日は出さない", () => {
    const g = calendarGrid(days, "2026-09-28", 17);
    expect(g.monthLabels).toEqual([
      { column: 3, month: 7 },
      { column: 7, month: 8 },
      { column: 12, month: 9 },
    ]);
  });

  test("濃さの境界は表示範囲の日だけで決める", () => {
    // 表示範囲の外（左端より前）の大きな値を含めても、7M は4段階のまま
    const g = calendarGrid([day("2026-06-06", 999e6), ...days], "2026-09-28", 17);
    const cell = g.columns.flat().find((c) => c.date === "2026-09-17");
    expect(cell?.level).toBe(4);
    expect(g.columns.flat().some((c) => c.date === "2026-06-06")).toBe(false);
  });
});
