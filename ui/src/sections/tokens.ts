import type { PeriodKey, PeriodView, Snapshot } from "../types";
import { dict, formatTokens, monthBarLabel, shortDate, weekdayOf } from "../i18n";
import { niceCeil } from "../scale";
import { el } from "../dom";

/** 棒がこの本数以下なら、棒の上に値を、すべての棒の下に日付を出す */
const LABEL_ALL_MAX = 7;

function place<T extends HTMLElement>(e: T, column: string, rowNo: number): T {
  e.style.gridColumn = column;
  e.style.gridRow = String(rowNo);
  return e;
}

/**
 * トークングラフ。7日は1日1本で、棒の下に日付と曜日。1か月と3か月は週ごとの棒で、棒の下に棒の初日（9/21〜）。
 * 1年は月ごとの棒で、棒の下に月の名前。棒が8本以上なら値はマウスを乗せたときの説明に回し、日付は新しい棒から数えて1本おきに出す
 */
export function tokenChart(p: PeriodView, period: PeriodKey, s: Snapshot): HTMLElement {
  const perDay = period === "7d";
  const perMonth = period === "365d";
  const t = dict(s.language);
  const bars = p.tokens;
  const many = bars.length > LABEL_ALL_MAX;
  const wrap = el("div", "tokens");
  // 利用のない期間は、0の棒を並べず他の欄と同じ一文にする
  if (p.tokenTotal === 0) {
    wrap.append(el("div", "muted small", t.noUsage));
    return wrap;
  }
  wrap.append(el("div", "muted small unit", t.activity.unit));
  const top = niceCeil(Math.max(0, ...bars.map((b) => b.tokens)));
  const chart = el("div", `chart${many ? " many" : ""}`);
  chart.style.gridTemplateColumns = `30px repeat(${bars.length}, minmax(0, 1fr))`;
  const axis = place(el("div", "axis"), "1", 2);
  const lines = place(el("div", "gridlines"), `2 / ${bars.length + 2}`, 2);
  for (const frac of [1, 0.5, 0]) {
    const tick = el("span", "tick", formatTokens(top * frac));
    tick.style.bottom = `${frac * 100}%`;
    axis.append(tick);
    const line = el("i");
    line.style.bottom = `${frac * 100}%`;
    lines.append(line);
  }
  chart.append(axis, lines);
  bars.forEach((b, i) => {
    const column = String(i + 2);
    const last = i === bars.length - 1;
    const label = perDay ? shortDate(b.start) : perMonth ? monthBarLabel(bars.map((x) => x.start), i, s.language) : t.activity.weekFrom(shortDate(b.start));
    chart.append(place(el("span", "value", many ? "" : formatTokens(b.tokens)), column, 1));
    const track = place(el("div", `track${last ? " today" : ""}`), column, 2);
    track.title = `${label} ${formatTokens(b.tokens)}`;
    const fill = el("i");
    fill.style.height = `${b.tokens === 0 ? 0 : Math.max(2, (b.tokens / top) * 100)}%`;
    track.append(fill);
    chart.append(track);
    const day = place(el("span", "muted day"), column, 3);
    if (!many || (bars.length - 1 - i) % 2 === 0) {
      day.append(el("span", "", label));
      if (perDay) day.append(el("span", "", weekdayOf(b.start, s.language)));
    }
    chart.append(day);
  });
  wrap.append(chart);
  wrap.append(el("div", "muted small total", t.activity.total(formatTokens(p.tokenTotal))));
  return wrap;
}
