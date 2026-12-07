import { describe, expect, test } from "bun:test";
import { leadAndSub } from "./sections/sessions";
import type { ModelRoleView, Role, SessionView } from "./types";

function row(label: string, role: Role, tokens: number, usd: number | null): ModelRoleView {
  return { model: label, label, role, turns: 1, tokens, cost: usd === null ? null : { usd, jpy: usd * 150 }, share: null };
}
function session(leadLabel: string | null, roles: ModelRoleView[]): SessionView {
  return { leadLabel, modelRoles: roles } as SessionView;
}

describe("会話の行のモデル名は、サブのモデルを全部、金額の多い順に並べる", () => {
  test("サブが2つなら両方を出し、金額の多い方が先", () => {
    const c = session("Opus 5.5", [row("Opus 5.5", "main", 900, 300), row("Haiku 4.5", "subagent", 9, 16), row("Sonnet 5", "subagent", 150, 52)]);
    expect(leadAndSub(c, "不明")).toBe("Opus 5.5 / Sonnet 5, Haiku 4.5");
  });
  test("金額が同じ（または不明）ならトークンの多い方が先", () => {
    const c = session("Opus 5", [row("A", "subagent", 5, null), row("B", "subagent", 50, null)]);
    expect(leadAndSub(c, "不明")).toBe("Opus 5 / B, A");
  });
  test("サブがなければ指揮役だけ、指揮役が分からなければ不明", () => {
    expect(leadAndSub(session("Opus 5", [row("Opus 5", "main", 1, 1)]), "不明")).toBe("Opus 5");
    expect(leadAndSub(session(null, []), "不明")).toBe("不明");
  });
});
