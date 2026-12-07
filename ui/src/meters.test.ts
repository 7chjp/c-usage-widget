import { describe, expect, test } from "bun:test";
import { WARM_BLOCKS, fillPercent, warmBlocks } from "./meters";

describe("Claude ウォームのブロック数", () => {
  test.each([
    [0, 0],
    [3, 1],
    [4.9, 1],
    [5, 1],
    [5.1, 2],
    [75, 15],
    [96, 20],
    [100, 20],
    // core で 0〜100 に収めた後の値が来るが、万一の範囲外でも20を超えず、負や NaN は0
    [104, 20],
    [-1, 0],
    [Number.NaN, 0],
  ])("使用率 %p は %p 個", (p, want) => {
    expect(warmBlocks(p)).toBe(want);
  });

  test("ブロックは20個", () => {
    expect(WARM_BLOCKS).toBe(20);
  });
});

describe("バーとリングの塗る割合", () => {
  test.each([
    [4, 4],
    [96, 96],
    [104, 100],
    [-3, 0],
    [Number.NaN, 0],
  ])("%p は %p%", (p, want) => {
    expect(fillPercent(p)).toBe(want);
  });
});
