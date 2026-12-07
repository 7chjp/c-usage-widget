import { describe, expect, test } from "bun:test";

// bun test には DOM が無いので、見出しの組み立てに要る分だけの最小の偽物を置く
class FakeNode {
  className = "";
  textContent = "";
  title = "";
  type = "";
  dataset: Record<string, string> = {};
  style: Record<string, string> = {};
  disabled = false;
  tabIndex = -1;
  id = "";
  children: FakeNode[] = [];
  attrs: Record<string, string> = {};
  listeners: Record<string, ((e: unknown) => void)[]> = {};
  constructor(public tag: string) {}
  get classList() {
    return {
      add: (c: string) => void (this.className = `${this.className} ${c}`.trim()),
      toggle: (c: string, on?: boolean) => { if (on) this.className = `${this.className} ${c}`.trim(); },
    };
  }
  append(...n: FakeNode[]) { this.children.push(...n); }
  prepend(...n: FakeNode[]) { this.children.unshift(...n); }
  setAttribute(k: string, v: string) { this.attrs[k] = v; }
  addEventListener(t: string, f: (e: unknown) => void) { (this.listeners[t] ??= []).push(f); }
  click() { for (const f of this.listeners.click ?? []) f({}); }
  all(): FakeNode[] { return [this, ...this.children.flatMap((c) => c.all())]; }
}
const g = globalThis as unknown as { document: unknown };
g.document = {
  createElement: (t: string) => new FakeNode(t),
  createElementNS: (_ns: string, t: string) => new FakeNode(t),
  createTextNode: (text: string) => Object.assign(new FakeNode("#text"), { textContent: text }),
};

const { settingsMenu } = await import("./sections/settings");
const { mockSnapshot } = await import("./mock");
const { dict } = await import("./i18n");

function handlers(calls: string[]) {
  return new Proxy({}, { get: (_t, k) => () => calls.push(String(k)) }) as never;
}

describe("設定メニューの終了ボタン", () => {
  for (const language of ["ja", "en"] as const) {
    for (const settingsTab of ["look", "display", "data"] as const) {
      test(`${language} ${settingsTab}: 押すと onQuit だけを呼び、説明を title に持つ`, () => {
        const s = mockSnapshot("normal", "terracotta", { language });
        const calls: string[] = [];
        const ui = { menuOpen: true, helpOpen: false, settingsTab, sessionTab: 0, projectTab: 0, exporting: false, exportResult: null } as never;
        (g.document as Record<string, unknown>).documentElement = {};
        (g.document as Record<string, unknown>).getElementById = () => null;
        (globalThis as Record<string, unknown>).getComputedStyle = () => ({ getPropertyValue: () => "#112233" });
        const menu = settingsMenu(s, ui, handlers(calls)) as unknown as FakeNode;
        const t = dict(language).menu;
        const hits = menu.all().filter((n) => n.tag === "button" && n.textContent === t.quit);
        expect(hits.length).toBe(1);
        expect(hits[0].title).toBe(t.quitHint);
        hits[0].click();
        expect(calls).toEqual(["onQuit"]);
      });
    }
  }

  for (const language of ["ja", "en"] as const) {
    test(`${language}: 位置と幅のリセットのボタンが押すと onResetGeometry だけを呼ぶ`, () => {
      const s = mockSnapshot("normal", "terracotta", { language });
      const calls: string[] = [];
      const ui = { menuOpen: true, helpOpen: false, settingsTab: "look", sessionTab: 0, projectTab: 0, exporting: false, exportResult: null } as never;
      (g.document as Record<string, unknown>).documentElement = {};
      (g.document as Record<string, unknown>).getElementById = () => null;
      (globalThis as Record<string, unknown>).getComputedStyle = () => ({ getPropertyValue: () => "#112233" });
      const menu = settingsMenu(s, ui, handlers(calls)) as unknown as FakeNode;
      const t = dict(language).menu;
      const hits = menu.all().filter((n) => n.tag === "button" && n.textContent === t.resetGeometry);
      expect(hits.length).toBe(1);
      expect(hits[0].title).toBe(t.resetGeometryHint);
      hits[0].click();
      expect(calls).toEqual(["onResetGeometry"]);
    });
  }

  test("リセットの文言", () => {
    expect(dict("en").menu.resetGeometry).toBe("Reset position and size");
    expect(dict("ja").menu.resetGeometry).toBe("位置と幅を初期に戻す");
  });

  test("文言は英語が Quit、日本語が 終了", () => {
    expect(dict("en").menu.quit).toBe("Quit");
    expect(dict("ja").menu.quit).toBe("終了");
  });
});
