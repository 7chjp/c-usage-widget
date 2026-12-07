/** "#rrggbb" を [r, g, b]（0〜255）に */
function rgb(hex: string): [number, number, number] {
  const n = Number.parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/** WCAG の相対輝度（0〜1） */
export function luminance(hex: string): number {
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  const [r, g, b] = rgb(hex).map(lin);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

/** 差し替える3色。null はその色を配色のままにする */
export type CustomColors = { accent: string | null; sub: string | null; background: string | null };

/**
 * 差し替えた色から、配色の CSS 変数を上書きする値を作る。
 * どの配色も --main（グラフの色）、--sub（強調の色）、--bg（背景）の3つから役割の色を作るので、
 * ここではその3つだけを替える。背景を替えたときは、文字の色を背景の明るさから決める
 * （明るい背景には暗い文字、暗い背景には明るい文字）
 */
export function customColorVars({ accent, sub, background }: CustomColors): Record<string, string> {
  const vars: Record<string, string> = {};
  if (accent) vars["--main"] = accent;
  if (sub) vars["--sub"] = sub;
  if (background) {
    const light = luminance(background) > 0.4;
    const fg = light ? "#1b1b1f" : "#f3eee8";
    vars["--bg"] = background;
    vars["--bg-solid"] = `color-mix(in srgb, ${background} 88%, ${fg})`;
    vars["--fg"] = fg;
    vars["--muted"] = `color-mix(in srgb, ${fg} 62%, ${background})`;
    vars["--rule"] = `color-mix(in srgb, ${fg} 14%, transparent)`;
    vars["--bar-track"] = `color-mix(in srgb, ${fg} 6%, transparent)`;
  }
  return vars;
}

/** 前回差し替えた変数を消してから、今回の分を当てる */
const CUSTOM_KEYS = ["--main", "--sub", "--bg", "--bg-solid", "--fg", "--muted", "--rule", "--bar-track"];

export function applyCustomColors(root: HTMLElement, colors: CustomColors): void {
  for (const k of CUSTOM_KEYS) root.style.removeProperty(k);
  for (const [k, v] of Object.entries(customColorVars(colors))) root.style.setProperty(k, v);
}

/** "#rgb"、"#rrggbb"、"rgb(r, g, b)"、"rgba(...)" を "#rrggbb" に。読めなければ黒 */
export function toHex(v: string): string {
  if (/^#[0-9a-f]{6}$/i.test(v)) return v.toLowerCase();
  if (/^#[0-9a-f]{3}$/i.test(v)) return `#${[...v.slice(1)].map((c) => c + c).join("")}`.toLowerCase();
  const m = v.match(/rgba?\(\s*(\d+)[,\s]+(\d+)[,\s]+(\d+)/i);
  if (!m) return "#000000";
  return `#${m.slice(1, 4).map((n) => Number(n).toString(16).padStart(2, "0")).join("")}`;
}
