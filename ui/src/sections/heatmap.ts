import type { Dict } from "../i18n/dict";
import { formatTokens } from "../i18n";
import { el } from "../dom";

/** 曜日×時のヒートマップ。grid は [曜日（0が日曜）][時] のトークン量 */
export function heatmapBody(grid: number[][], t: Dict): HTMLElement {
  const max = Math.max(0, ...grid.flat());
  if (max === 0) return el("div", "muted small", t.noUsage);
  const g = el("div", "heat");
  grid.forEach((hours, day) => {
    g.append(el("span", "muted heat-label", t.weekdays[day]));
    hours.forEach((tokens, hour) => {
      const cell = el("i");
      cell.style.opacity = tokens === 0 ? "0.06" : String(0.15 + 0.85 * (tokens / max));
      cell.title = t.heatmap.cell(t.weekdays[day], hour, formatTokens(tokens));
      g.append(cell);
    });
  });
  g.append(el("span"));
  for (let hour = 0; hour < 24; hour++) g.append(el("span", "muted heat-hour", hour % 6 === 0 ? String(hour) : ""));
  return g;
}
