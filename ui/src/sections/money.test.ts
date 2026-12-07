import { describe, expect, test } from "bun:test";
import { sumMoney } from "./money";

describe("sumMoney", () => {
  test("ドルと円をそれぞれ足す", () => {
    expect(sumMoney([{ usd: 10, jpy: 1500 }, { usd: 2.5, jpy: 380 }, { usd: -1, jpy: -150 }])).toEqual({ usd: 11.5, jpy: 1730 });
  });

  test("空なら0", () => {
    expect(sumMoney([])).toEqual({ usd: 0, jpy: 0 });
  });
});
