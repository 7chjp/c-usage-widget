import { describe, expect, test } from "bun:test";
import { PROJECT_TIE, SESSION_TIE, activityPeriodChoice, compareId, hourlyPeriod, logNoteFrom, sessionTabIndex, sortedTop, withPeriod } from "./view";
import type { Periods } from "./types";

const base: Periods = { daily: "7d", hourly: "30d", breakdown: "7d", cache: "7d" };

describe("期間の持ち方", () => {
  test("時間帯のタブで3か月にしても、日別のタブの期間は変わらない", () => {
    const next = withPeriod(base, "hourly", "90d");
    expect(next).toEqual({ daily: "7d", hourly: "90d", breakdown: "7d", cache: "7d" });
  });

  test("日別で1か月にしても、時間帯と内訳は変わらない", () => {
    expect(withPeriod(base, "daily", "30d")).toEqual({ daily: "30d", hourly: "30d", breakdown: "7d", cache: "7d" });
  });

  test("時間帯に7日を入れると1か月になる", () => {
    expect(withPeriod(base, "hourly", "7d").hourly).toBe("30d");
    expect(hourlyPeriod("7d")).toBe("30d");
    expect(hourlyPeriod("90d")).toBe("90d");
    expect(hourlyPeriod("365d")).toBe("365d");
  });
});

describe("使い方の推移の期間の切り替え", () => {
  test("日別は4つ、時間帯は1か月と3か月と1年、稼働マスは出さない", () => {
    expect(activityPeriodChoice("daily", base)).toEqual({ choices: ["7d", "30d", "90d", "365d"], current: "7d", slot: "daily" });
    expect(activityPeriodChoice("hourly", { ...base, hourly: "90d" })).toEqual({
      choices: ["30d", "90d", "365d"],
      current: "90d",
      slot: "hourly",
    });
    expect(activityPeriodChoice("calendar", base)).toBeNull();
  });

  test("保存値が7日の時間帯は1か月として選ばれて見える", () => {
    expect(activityPeriodChoice("hourly", { ...base, hourly: "7d" })?.current).toBe("30d");
  });
});

describe("ログの範囲の注記", () => {
  test.each([
    ["2026-08-30", "2026-08-15", null],
    ["2026-08-15", "2026-08-15", null],
    ["2026-07-01", "2026-08-15", "2026-08-15"],
    ["2026-07-01", null, null],
  ] as const)("期間の初日 %s、ログの最古 %s なら %s", (from, logStart, want) => {
    expect(logNoteFrom(from, logStart)).toBe(want);
  });
});

describe("会話のタブ", () => {
  test("期間内の会話が2件なら、3つ目を選んでいても2つ目に寄せる", () => {
    expect(sessionTabIndex(2, 2)).toBe(1);
    expect(sessionTabIndex(0, 2)).toBe(0);
    expect(sessionTabIndex(1, 5)).toBe(1);
    expect(sessionTabIndex(4, 5)).toBe(4);
    expect(sessionTabIndex(6, 5)).toBe(4);
    expect(sessionTabIndex(-1, 3)).toBe(0);
    expect(sessionTabIndex(1, 0)).toBe(0);
  });
});

describe("一覧の並べ方と件数", () => {
  const m = (usd: number) => ({ usd, jpy: usd * 150 });
  const rows = [
    { id: "a", cost: m(1), tokens: 500, lastAt: "2026-09-27T03:00:00Z" },
    { id: "b", cost: m(9), tokens: 100, lastAt: "2026-09-20T03:00:00Z" },
    { id: "c", cost: null, tokens: 900, lastAt: "2026-09-25T03:00:00Z" },
    { id: "d", cost: m(4), tokens: 300, lastAt: "2026-09-26T03:00:00Z" },
  ];
  const ids = (xs: { id: string }[]) => xs.map((x) => x.id);
  const TIE = { id: (r: { id: string }) => r.id, recentFirst: false };

  test("金額順は多い順で、金額のない行は後ろ", () => {
    expect(ids(sortedTop(rows, "cost", 10, TIE))).toEqual(["b", "d", "a", "c"]);
  });

  test("トークン順と新しい順", () => {
    expect(ids(sortedTop(rows, "tokens", 10, TIE))).toEqual(["c", "a", "d", "b"]);
    expect(ids(sortedTop(rows, "recent", 10, TIE))).toEqual(["a", "d", "c", "b"]);
  });

  test("先頭の件数だけを返し、元の配列は変えない", () => {
    expect(ids(sortedTop(rows, "cost", 2, TIE))).toEqual(["b", "d"]);
    expect(sortedTop(rows, "cost", 0, TIE)).toEqual([]);
    expect(ids(rows)).toEqual(["a", "b", "c", "d"]);
  });

  test("同じ値の行は id の順（Rust の同値の決め方と同じ）", () => {
    const same = [
      { id: "y", cost: m(1), tokens: 1, lastAt: "2026-09-27T03:00:00Z" },
      { id: "x", cost: m(1), tokens: 1, lastAt: "2026-09-27T03:00:00Z" },
      { id: "w", cost: null, tokens: 1, lastAt: "2026-09-27T03:00:00Z" },
      { id: "z", cost: null, tokens: 1, lastAt: "2026-09-27T03:00:00Z" },
    ];
    expect(ids(sortedTop(same, "cost", 4, TIE))).toEqual(["x", "y", "w", "z"]);
    expect(ids(sortedTop([...same].reverse(), "cost", 4, TIE))).toEqual(["x", "y", "w", "z"]);
  });

  test("会話は金額が同じなら新しい順、さらに同じなら id", () => {
    const rs = [
      { sessionId: "b", cost: m(1), tokens: 1, lastAt: "2026-09-20T00:00:00Z" },
      { sessionId: "a", cost: m(1), tokens: 1, lastAt: "2026-09-20T00:00:00Z" },
      { sessionId: "c", cost: m(1), tokens: 1, lastAt: "2026-09-27T00:00:00Z" },
    ];
    expect(sortedTop(rs, "cost", 3, SESSION_TIE).map((r) => r.sessionId)).toEqual(["c", "a", "b"]);
    expect(sortedTop(rs, "tokens", 3, SESSION_TIE).map((r) => r.sessionId)).toEqual(["c", "a", "b"]);
  });

  test("サブ順はサブエージェントの割合の多い順で、同じなら新しい順、さらに同じなら id", () => {
    const rs = [
      { sessionId: "a", cost: m(9), tokens: 9, lastAt: "2026-09-27T00:00:00Z", subagentShare: 0.1 },
      { sessionId: "c", cost: m(1), tokens: 1, lastAt: "2026-09-20T00:00:00Z", subagentShare: 0.5 },
      { sessionId: "b", cost: m(1), tokens: 1, lastAt: "2026-09-20T00:00:00Z", subagentShare: 0.5 },
      { sessionId: "d", cost: m(1), tokens: 1, lastAt: "2026-09-26T00:00:00Z", subagentShare: 0.5 },
    ];
    expect(sortedTop(rs, "sub", 3, SESSION_TIE).map((r) => r.sessionId)).toEqual(["d", "b", "c"]);
    expect(sortedTop(rs, "sub", 4, SESSION_TIE).map((r) => r.sessionId)).toEqual(["d", "b", "c", "a"]);
  });

  test("プロジェクトは同じ値なら名前の順で、名前なしが先", () => {
    const at = "2026-09-27T00:00:00Z";
    const ps = [
      { name: "beta", cost: m(0), tokens: 1, lastAt: at },
      { name: null, cost: m(0), tokens: 1, lastAt: at },
      { name: "alpha", cost: m(0), tokens: 1, lastAt: at },
    ];
    for (const sort of ["cost", "tokens", "recent"] as const) {
      expect(sortedTop(ps, sort, 2, PROJECT_TIE).map((r) => r.name)).toEqual([null, "alpha"]);
    }
  });

  test("id の比較はコードポイントの順", () => {
    expect(compareId("a", "b")).toBeLessThan(0);
    expect(compareId("ab", "a")).toBeGreaterThan(0);
    // UTF-16 の順なら U+FF5E が U+1F600 の後ろになるが、コードポイントの順では前
    expect(compareId("\uFF5E", "\u{1F600}")).toBeLessThan(0);
  });

  test("選んでいる行は出している件数に収める", () => {
    expect(sessionTabIndex(7, sortedTop(rows, "cost", 3, TIE).length)).toBe(2);
  });
});
