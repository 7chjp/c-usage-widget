import { describe, expect, test } from "bun:test";
import { customColorVars, luminance, toHex } from "./customColors";

describe("色の差し替え", () => {
  test("何も差し替えなければ変数を上書きしない", () => {
    expect(customColorVars({ accent: null, sub: null, background: null })).toEqual({});
  });

  test("アクセントだけなら地と文字は配色のまま", () => {
    const v = customColorVars({ accent: "#ff3cac", sub: null, background: null });
    expect(v["--main"]).toBe("#ff3cac");
    expect(v["--bg"]).toBeUndefined();
    expect(v["--fg"]).toBeUndefined();
    // メーターの色は変えない
    expect(v["--sub"]).toBeUndefined();
  });

  test("メーターの色だけなら --sub だけを替える", () => {
    expect(customColorVars({ accent: null, sub: "#3ae6ff", background: null })).toEqual({ "--sub": "#3ae6ff" });
  });

  test("明るい地には暗い文字、暗い地には明るい文字", () => {
    expect(customColorVars({ accent: null, sub: null, background: "#f7f7f9" })["--fg"]).toBe("#1b1b1f");
    expect(customColorVars({ accent: null, sub: null, background: "#1a1020" })["--fg"]).toBe("#f3eee8");
  });

  test("輝度は白が1、黒が0", () => {
    expect(luminance("#ffffff")).toBeCloseTo(1);
    expect(luminance("#000000")).toBeCloseTo(0);
  });
});

describe("色の値を #rrggbb にそろえる", () => {
  test("いろいろな書き方", () => {
    expect(toHex("#ABCDEF")).toBe("#abcdef");
    expect(toHex("#abc")).toBe("#aabbcc");
    expect(toHex("rgba(32, 34, 38, .55)")).toBe("#202226");
    expect(toHex("color-mix(in srgb, red 50%, blue)")).toBe("#000000");
  });
});
