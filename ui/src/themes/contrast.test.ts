import { describe, expect, test } from "bun:test";
import { readFileSync } from "node:fs";

// ×ボタンのホバー色（--danger = --level-critical）の、各配色の地に対する比を測る。比は WCAG の相対輝度で、3:1 以上を求める
const css = (name: string) => readFileSync(new URL(`./${name}.css`, import.meta.url), "utf8");
const hex = (text: string, prop: string) => text.match(new RegExp(`${prop}:\\s*(#[0-9a-fA-F]{6})`))?.[1];
const rgb = (h: string) => [1, 3, 5].map((i) => parseInt(h.slice(i, i + 2), 16));
const lum = (c: number[]) => {
  const [r, g, b] = c.map((v) => (v / 255 <= 0.03928 ? v / 255 / 12.92 : ((v / 255 + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
const ratio = (a: number[], b: number[]) => {
  const [hi, lo] = [lum(a), lum(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};
const mix = (fg: number[], bg: number[], p: number) => fg.map((v, i) => Math.round(v * p + bg[i] * (1 - p)));

const baseRed = hex(css("base"), "--level-critical")!;
const cases: [string, string, string][] = [];
for (const name of ["terracotta", "graphite", "neon", "amethyst"]) {
  const t = css(name);
  cases.push([name, hex(t, "--level-critical") ?? baseRed, hex(t, "--bg")!]);
}
const sys = css("system");
const [light, dark] = sys.split("@media (prefers-color-scheme: dark)");
cases.push(["system-light", hex(light, "--level-critical") ?? baseRed, hex(light, "--bg")!]);
cases.push(["system-dark", hex(dark, "--level-critical") ?? baseRed, hex(dark, "--bg")!]);

describe("×ボタンの赤（--danger）は、どの配色でも地との比が 3:1 以上", () => {
  for (const [name, danger, bg] of cases) {
    test(name, () => {
      expect(danger).toBeDefined();
      expect(bg).toBeDefined();
      expect(ratio(rgb(danger), rgb(bg))).toBeGreaterThanOrEqual(3);
      // ホバーの地は赤の16%を重ねた色（base.css の .icon-btn.close:hover と同じ割合）
      expect(ratio(rgb(danger), mix(rgb(danger), rgb(bg), 0.16))).toBeGreaterThanOrEqual(3);
    });
  }
  test("base.css のホバーは 16% の赤の地と --danger を使う（この試験の前提）", () => {
    const b = css("base");
    expect(b).toContain("color-mix(in srgb, var(--danger) 16%, transparent)");
    expect(b).toContain(".panel { --danger: var(--level-critical); }");
  });
});
