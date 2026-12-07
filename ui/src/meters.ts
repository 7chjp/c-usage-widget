import type { Theme } from "./types";

/** Claude ウォームのブロックの数 */
export const WARM_BLOCKS = 20;

/** ウォームで塗るブロックの数。ceil(p ÷ 5)。p が0より大きければ最低1、100で20 */
export function warmBlocks(p: number): number {
  if (!(p > 0)) return 0;
  return Math.min(WARM_BLOCKS, Math.max(1, Math.ceil(p / 5)));
}

/** バーの幅とリングの弧の割合（0〜100）。数でなければ0 */
export function fillPercent(p: number): number {
  return Number.isFinite(p) ? Math.min(100, Math.max(0, p)) : 0;
}

/** 細いバー。左から使用量を濃い色で、右の残りは同じ色の薄い色（CSS の .meter-bar の背景） */
function bar(p: number): HTMLElement {
  const outer = document.createElement("div");
  outer.className = "meter-bar";
  const fill = document.createElement("i");
  fill.style.width = `${fillPercent(p)}%`;
  outer.append(fill);
  return outer;
}

/** 20区切りのブロック。左から warmBlocks(p) 個を塗る */
function segments(p: number): HTMLElement {
  const row = document.createElement("div");
  row.className = "meter-seg";
  const on = warmBlocks(p);
  for (let i = 0; i < WARM_BLOCKS; i++) {
    const s = document.createElement("i");
    if (i < on) s.className = "on";
    row.append(s);
  }
  return row;
}

/** p は core が求めた表示用の使用率（displayPercent） */
export function meter(theme: Theme, p: number): Element {
  if (theme === "terracotta") return segments(p);
  return bar(p);
}
