import { describe, expect, test } from "bun:test";
import { effectiveSort, groupModelRoles, nextSort, subagentTokenShare } from "./modelTable";
import type { ModelRoleView, Role } from "./types";

function row(label: string, role: Role, tokens: number, usd: number | null, turns: number, share: number | null): ModelRoleView {
  return { model: label, label, role, turns, tokens, cost: usd === null ? null : { usd, jpy: usd * 150 }, share };
}

// 設計書の例に近い表。割合は円換算の割合
const rows: ModelRoleView[] = [
  row("Sonnet 5", "subagent", 150_000_000, 52, 75, 0.078),
  row("Opus 5.5", "main", 610_000_000, 420, 144, 0.629),
  row("Haiku 4.5", "subagent", 9_000_000, 16, 12, 0.024),
  row("Opus 5", "main", 21_000_000, 180, 20, 0.269),
];

describe("役割ごとの小計", () => {
  test("メイン、サブの順で、小計は役割ごとの合計と一致する", () => {
    const g = groupModelRoles(rows, { key: "cost", desc: true });
    expect(g.map((x) => x.role)).toEqual(["main", "subagent"]);
    expect(g[0].tokens).toBe(631_000_000);
    expect(g[0].turns).toBe(164);
    expect(g[0].cost?.usd).toBe(600);
    expect(g[0].cost?.jpy).toBe(90_000);
    expect(g[0].share).toBeCloseTo(0.898, 6);
    expect(g[1].tokens).toBe(159_000_000);
    expect(g[1].cost?.usd).toBe(68);
    expect(g.flatMap((x) => x.rows).length).toBe(rows.length);
  });

  test("サブ 計のトークン量の比は、第2版のサブエージェントの割合（トークン量の割合）と一致する", () => {
    const g = groupModelRoles(rows, { key: "cost", desc: true });
    const mixSubagentShare = (150_000_000 + 9_000_000) / (150_000_000 + 610_000_000 + 9_000_000 + 21_000_000);
    expect(subagentTokenShare(g)).toBeCloseTo(mixSubagentShare, 12);
  });

  test("行のない役割は出さない", () => {
    const g = groupModelRoles(rows.filter((r) => r.role === "main"), { key: "cost", desc: true });
    expect(g.map((x) => x.role)).toEqual(["main"]);
    expect(subagentTokenShare(g)).toBe(0);
    expect(subagentTokenShare([])).toBe(0);
  });
});

describe("並べ替え", () => {
  test("並べ替えは役割の中だけで行い、役割の順は変えない", () => {
    const g = groupModelRoles(rows, { key: "tokens", desc: true });
    expect(g[0].rows.map((r) => r.label)).toEqual(["Opus 5.5", "Opus 5"]);
    expect(g[1].rows.map((r) => r.label)).toEqual(["Sonnet 5", "Haiku 4.5"]);
    const asc = groupModelRoles(rows, { key: "tokens", desc: false });
    expect(asc[0].role).toBe("main");
    expect(asc[0].rows.map((r) => r.label)).toEqual(["Opus 5", "Opus 5.5"]);
    expect(asc[1].rows.map((r) => r.label)).toEqual(["Haiku 4.5", "Sonnet 5"]);
  });

  test("モデル名で並べられる", () => {
    const g = groupModelRoles(rows, { key: "model", desc: false });
    expect(g[1].rows.map((r) => r.label)).toEqual(["Haiku 4.5", "Sonnet 5"]);
    const d = groupModelRoles(rows, { key: "model", desc: true });
    expect(d[1].rows.map((r) => r.label)).toEqual(["Sonnet 5", "Haiku 4.5"]);
  });

  test("単価のない行は金額と割合のどちらの向きでも最後。小計の金額は単価のある行だけ", () => {
    const withUnpriced = [...rows, row("Opus 9", "main", 999_000_000, null, 1, null)];
    for (const desc of [true, false]) {
      for (const key of ["cost", "share"] as const) {
        const g = groupModelRoles(withUnpriced, { key, desc });
        expect(g[0].rows[g[0].rows.length - 1].label).toBe("Opus 9");
      }
    }
    const g = groupModelRoles(withUnpriced, { key: "cost", desc: true });
    expect(g[0].partlyUnpriced).toBe(true);
    expect(g[0].cost?.usd).toBe(600);
    expect(g[1].partlyUnpriced).toBe(false);
  });

  test("渡した配列の並びは変えない", () => {
    const before = rows.map((r) => r.label);
    groupModelRoles(rows, { key: "tokens", desc: false });
    expect(rows.map((r) => r.label)).toEqual(before);
  });

  test("ターン数の列が隠れているときは円換算の多い順として扱う", () => {
    expect(effectiveSort({ key: "turns", desc: false }, false)).toEqual({ key: "cost", desc: true });
    expect(effectiveSort({ key: "turns", desc: false }, true)).toEqual({ key: "turns", desc: false });
    expect(effectiveSort({ key: "tokens", desc: false }, false)).toEqual({ key: "tokens", desc: false });
  });

  test("同じ列をもう一度押すと逆順、別の列は数値なら多い順、モデルなら名前順から", () => {
    expect(nextSort({ key: "cost", desc: true }, "cost")).toEqual({ key: "cost", desc: false });
    expect(nextSort({ key: "cost", desc: false }, "cost")).toEqual({ key: "cost", desc: true });
    expect(nextSort({ key: "cost", desc: true }, "tokens")).toEqual({ key: "tokens", desc: true });
    expect(nextSort({ key: "cost", desc: true }, "model")).toEqual({ key: "model", desc: false });
  });
});
