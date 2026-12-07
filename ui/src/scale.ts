const STEPS = [1, 1.5, 2, 3, 5];

/** 目盛りの上端。1、1.5、2、3、5 に10の累乗を掛けた値のうち、max 以上で最小のもの。max が0以下なら1M */
export function niceCeil(max: number): number {
  if (!(max > 0)) return 1_000_000;
  for (let p = 10 ** Math.floor(Math.log10(max)); ; p *= 10) {
    for (const s of STEPS) if (s * p >= max) return s * p;
  }
}

/** 金額の目盛りの上端。最大が0以下なら unit（円は1万、ドルは100） */
export function moneyAxisTop(max: number, unit: number): number {
  return max > 0 ? niceCeil(max) : unit;
}
