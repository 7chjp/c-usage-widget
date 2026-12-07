import { describe, expect, test } from "bun:test";

// bun test には DOM が無いので、枠の欄と設定の表示タブの組み立てに要る分だけの最小の偽物を置く
class FakeNode {
  className = "";
  textContent = "";
  title = "";
  type = "";
  checked = false;
  value = "";
  dataset: Record<string, string> = {};
  children: FakeNode[] = [];
  attrs: Record<string, string> = {};
  listeners: Record<string, ((e: unknown) => void)[]> = {};
  constructor(public tag: string) {}
  get classList() {
    return { add: (c: string) => void (this.className = `${this.className} ${c}`.trim()) };
  }
  append(...n: FakeNode[]) { this.children.push(...n); }
  prepend(...n: FakeNode[]) { this.children.unshift(...n); }
  setAttribute(k: string, v: string) { this.attrs[k] = v; }
  addEventListener(t: string, f: (e: unknown) => void) { (this.listeners[t] ??= []).push(f); }
  fire(t: string) { for (const f of this.listeners[t] ?? []) f({}); }
  all(): FakeNode[] { return [this, ...this.children.flatMap((c) => c.all())]; }
  text(): string { return this.all().map((n) => n.textContent).join("|"); }
}
const g = globalThis as unknown as { document: unknown };
g.document = {
  createElement: (t: string) => new FakeNode(t),
  createElementNS: (_ns: string, t: string) => new FakeNode(t),
};

const { quotaSection } = await import("./sections/quota");
const { settingsMenu } = await import("./sections/settings");
const { mockSnapshot } = await import("./mock");
const { dict } = await import("./i18n");
import type { Snapshot } from "./types";

function handlers(calls: string[]) {
  return new Proxy({}, { get: (_t, k) => (...a: unknown[]) => calls.push(`${String(k)}(${a.join(",")})`) }) as never;
}
function empty(over: Partial<Snapshot> = {}): Snapshot {
  const s = mockSnapshot("normal", "terracotta");
  return { ...s, useLoginToken: false, showQuota: true, quota: { ...s.quota, windows: [], issue: "noStatuslineData", source: "none", fetchedAt: null }, ...over };
}
const find = (n: FakeNode, text: string) => n.all().find((x) => x.tag === "button" && x.textContent === text)!;

describe("枠の欄: 読み取りオフで statusLine も未登録", () => {
  for (const language of ["ja", "en"] as const) {
    test(`${language}: 理由の文と2つのボタンを出し、押すと対応するハンドラだけを呼ぶ`, () => {
      const s = empty({ language });
      const q = dict(language).quotaOff;
      const calls: string[] = [];
      const sec = quotaSection(s, handlers(calls)) as unknown as FakeNode;
      expect(sec.className).toContain("quota-off");
      expect(sec.text()).toContain(q.text);
      find(sec, q.hide).fire("click");
      expect(calls).toEqual(["onShowQuota(false)"]);
      find(sec, q.enable).fire("click");
      expect(calls).toEqual(["onShowQuota(false)", "onUseLoginToken(true)"]);
    });
  }

  test("読み取りがオンなら、この空の状態は出さない（ボタンが無い）", () => {
    const sec = quotaSection(empty({ useLoginToken: true }), handlers([])) as unknown as FakeNode | null;
    expect(sec === null || !sec.className.includes("quota-off")).toBe(true);
  });

  test("statusLine の値があるときは今までどおり値と最終更新を出す", () => {
    const base = mockSnapshot("normal", "terracotta");
    const s = { ...base, useLoginToken: false, quota: { ...base.quota, source: "statusline" as const, issue: null } };
    const sec = quotaSection(s, handlers([])) as unknown as FakeNode;
    expect(sec.className).not.toContain("quota-off");
    expect(sec.all().some((n) => n.className.includes("window"))).toBe(true);
    expect(sec.all().some((n) => n.className.includes("statusline-age"))).toBe(true);
  });

  test("showQuota が false なら枠の欄そのものを出さない", () => {
    expect(quotaSection(empty({ showQuota: false }), handlers([]))).toBeNull();
    expect(quotaSection({ ...mockSnapshot("normal", "terracotta"), showQuota: false }, handlers([]))).toBeNull();
  });
});

describe("設定の表示タブ: 枠の表示", () => {
  test("チェックボックスの切り替えが onShowQuota に届く", () => {
    const s = mockSnapshot("normal", "terracotta");
    const calls: string[] = [];
    const ui = { menuOpen: true, helpOpen: false, settingsTab: "display", sessionTab: 0, projectTab: 0, exporting: false, exportResult: null } as never;
    const menu = settingsMenu({ ...s, showQuota: true }, ui, handlers(calls)) as unknown as FakeNode;
    const label = dict(s.language).menu.showQuota;
    const rowNode = menu.all().find((n) => n.children.some((c) => c.textContent === label))!;
    const box = rowNode.all().find((n) => n.type === "checkbox")!;
    expect(box.checked).toBe(true);
    box.checked = false;
    box.fire("change");
    expect(calls).toEqual(["onShowQuota(false)"]);
  });
});
