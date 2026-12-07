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

const { header, footer, render } = await import("./render");
const { mockSnapshot } = await import("./mock");
const { dict } = await import("./i18n");

function handlers(calls: string[]) {
  return new Proxy({}, { get: (_t, k) => () => calls.push(String(k)) }) as never;
}

describe("見出しの閉じるボタン", () => {
  for (const state of ["normal", "pinned"] as const) {
    test(`${state}: 右端に置き、押すと onClose だけを呼ぶ`, () => {
      const s = mockSnapshot(state, "terracotta");
      const calls: string[] = [];
      const head = header(s, handlers(calls)) as unknown as FakeNode;
      const right = head.all().find((n) => n.className === "head-right")!;
      const last = right.children[right.children.length - 1];
      const label = dict(s.language).action.close;
      expect(last.className.split(" ")).toContain("close");
      expect(last.attrs["aria-label"]).toBe(label);
      expect(last.title).toBe(label);
      expect(last.all().some((n) => (n.attrs.class ?? "").includes("icon-close"))).toBe(true);
      last.click();
      expect(calls).toEqual(["onClose"]);
    });
  }

  for (const state of ["normal", "pinned"] as const) {
    test(`${state}: 見出しはつねにドラッグ領域で、ボタンはその子のまま（ボタン側で mousedown を奪わない）`, () => {
      const head = header(mockSnapshot(state, "terracotta"), handlers([])) as unknown as FakeNode;
      expect(head.dataset.tauriDragRegion).toBe("deep");
      expect(head.className.split(" ")).toContain("draggable");
    });
  }
});

describe("Advisor の説明は使い方の画面にあり、フッターには注記を置かない", () => {
  function rendered(helpOpen: boolean, language: "ja" | "en") {
    const s = mockSnapshot("normal", "terracotta", { language });
    const ui = { helpOpen, menuOpen: false, exporting: false } as never;
    const root = new FakeNode("div") as FakeNode & { querySelector: () => null; replaceChildren: (...n: FakeNode[]) => void };
    root.querySelector = () => null;
    root.replaceChildren = (...n) => { root.children = n; };
    (g.document as Record<string, unknown>).documentElement = {};
    render(root as never, s, ui, handlers([]));
    return { s, root };
  }

  for (const language of ["ja", "en"] as const) {
    test(`${language}: 使い方を開くと Advisor の説明が出る`, () => {
      const { root } = rendered(true, language);
      const help = root.all().find((n) => n.className === "help-view")!;
      const text = help.all().map((n) => n.textContent).join("\n");
      const key = language === "ja" ? "トークンと金額に Advisor の消費は含みません" : "Tokens and costs do not include Advisor usage";
      expect(text).toContain(key);
    });

    test(`${language}: フッターに advisor の注記はなく、左は書き出しの結果だけ、右にアイコン`, () => {
      const { root } = rendered(false, language);
      expect(root.all().some((n) => n.className.includes("advisor"))).toBe(false);
      const bar = root.all().find((n) => n.className === "foot-bar")!;
      expect(bar.children[0].className).toBe("foot-left");
      expect(bar.children[0].children.length).toBe(0);
      expect(bar.children[1].className).toBe("foot-buttons");
    });
  }
});

describe("統計の書き出しはβ版と分かる", () => {
  for (const lang of ["ja", "en"] as const) {
    test(`${lang}: 書き出しボタンの名前に beta の語がある`, async () => {
      const word = lang === "ja" ? "β版" : "beta";
      const t = dict(lang).action;
      expect(t.export).toContain(word);
      const s = mockSnapshot("normal", "terracotta");
      s.language = lang;
      const ui = { helpOpen: false, menuOpen: false, exporting: false } as never;
      const f = footer(s, ui, handlers([])) as unknown as FakeNode;
      const btn = f.all().find((n) => n.tag === "button" && n.attrs["aria-label"] === t.export);
      expect(btn).toBeDefined();
      expect(btn!.title).toContain(word);
    });
  }
});

describe("ログを読み終えるまでは読み込み中の案内を出す", () => {
  const ui = { helpOpen: false, menuOpen: false, exporting: false } as never;
  function rendered(scanned: boolean, language: "ja" | "en") {
    const s = mockSnapshot("normal", "terracotta", { language });
    if (!scanned) s.usage.scannedAt = null;
    const root = new FakeNode("div") as FakeNode & { querySelector: () => null; replaceChildren: (...n: FakeNode[]) => void };
    root.querySelector = () => null;
    root.replaceChildren = (...n) => { root.children = n; };
    (g.document as Record<string, unknown>).documentElement = {};
    render(root as never, s, ui, handlers([]));
    return { s, texts: root.all().map((n) => n.textContent), classes: root.all().map((n) => n.className) };
  }
  for (const language of ["ja", "en"] as const) {
    test(`${language}: 未読込なら案内がある`, () => {
      const { s, texts, classes } = rendered(false, language);
      expect(texts).toContain(dict(s.language).loading.text);
    });
    test(`${language}: 読み終えたら案内は消える`, () => {
      const { s, texts } = rendered(true, language);
      expect(texts).not.toContain(dict(s.language).loading.text);
    });
  }
});

describe("ピンのツールチップは押したときにすることを言う", () => {
  const expected = {
    en: { normal: "Keep open", pinned: "Hide when I click elsewhere" },
    ja: { normal: "開いたままにする", pinned: "ほかを触ったら隠す" },
  } as const;
  for (const language of ["en", "ja"] as const) {
    for (const state of ["normal", "pinned"] as const) {
      test(`${language} ${state}: ${expected[language][state]}`, () => {
        const s = mockSnapshot(state, "terracotta", { language });
        const calls: string[] = [];
        const head = header(s, handlers(calls)) as unknown as FakeNode;
        const pin = head.all().find((n) => n.tag === "button" && n.all().some((c) => (c.attrs.class ?? "").includes("icon-pin")))!;
        expect(pin.title).toBe(expected[language][state]);
        expect(pin.attrs["aria-label"]).toBe(expected[language][state]);
        pin.click();
        expect(calls).toEqual(["onPin"]);
      });
    }
  }
});

describe("左右のつかみはピン留めの有無によらず置く", () => {
  for (const state of ["normal", "pinned"] as const) {
    test(`${state}: grip-west と grip-east がある`, () => {
      const s = mockSnapshot(state, "terracotta");
      const ui = { helpOpen: false, menuOpen: false, exporting: false } as never;
      const root = new FakeNode("div") as FakeNode & { querySelector: () => null; replaceChildren: (...n: FakeNode[]) => void };
      root.querySelector = () => null;
      root.replaceChildren = (...n) => { root.children = n; };
      (g.document as Record<string, unknown>).documentElement = {};
      render(root as never, s, ui, handlers([]));
      const classes = root.children.map((n) => n.className);
      expect(classes).toContain("grip grip-west");
      expect(classes).toContain("grip grip-east");
    });
  }
});
