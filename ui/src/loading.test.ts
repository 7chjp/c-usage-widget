import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";

// bun test には DOM が無いので、案内の組み立てに要る分だけの最小の偽物を置く
class FakeNode {
  className = "";
  textContent = "";
  children: FakeNode[] = [];
  attrs: Record<string, string> = {};
  constructor(public tag: string) {}
  append(...n: FakeNode[]) { this.children.push(...n); }
  setAttribute(k: string, v: string) { this.attrs[k] = v; }
  all(): FakeNode[] { return [this, ...this.children.flatMap((c) => c.all())]; }
}
(globalThis as unknown as { document: unknown }).document = { createElement: (t: string) => new FakeNode(t) };

const { loadingNotice } = await import("./render");
const { mockSnapshot } = await import("./mock");
const { dict } = await import("./i18n");

describe("読み込み中の案内", () => {
  for (const language of ["ja", "en"] as const) {
    test(`${language}: 案内の文と進行表示を出す`, () => {
      const s = mockSnapshot("normal", "terracotta", { language });
      const box = loadingNotice(s) as unknown as FakeNode;
      const t = dict(language).loading;
      const texts = box.all().map((n) => n.textContent);
      expect(texts).toContain(t.text);
      expect(texts).toContain(t.note);
      expect(box.attrs.role).toBe("status");
      expect(box.all().some((n) => n.className === "loading-bar" && n.attrs["aria-hidden"] === "true")).toBe(true);
    });
  }

  test("ja と en で文が違い、空ではない", () => {
    expect(dict("ja").loading.text).not.toBe(dict("en").loading.text);
    expect(dict("ja").loading.text.length).toBeGreaterThan(0);
  });

  test("index.html の下絵の文が辞書と同じ（描画が始まる前にも同じ文が出る）", () => {
    const html = readFileSync(new URL("../index.html", import.meta.url), "utf8");
    expect(html).toContain(`data-ja="${dict("ja").loading.text}"`);
    expect(html).toContain(`data-en="${dict("en").loading.text}"`);
    expect(html).toContain('id="boot"');
  });
});
