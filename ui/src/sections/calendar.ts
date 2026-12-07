import type { Snapshot } from "../types";
import { CELL, LABEL_COLUMN, calendarGrid, measuredWeekCount } from "../calendar";
import { dayText, dict, formatTokens, moneyShort, ymd } from "../i18n";
import { el } from "../dom";

/** 稼働マス。週数は幅で決まるので期間の切り替えはなく、範囲（直近17週）を1行で出す */
export function calendarBody(s: Snapshot): HTMLElement {
  const t = dict(s.language);
  const weeks = measuredWeekCount(s.panelWidth);
  const g = calendarGrid(s.stats.calendar, ymd(new Date(s.generatedAt)), weeks);
  const wrap = el("div", "calendar");
  wrap.dataset.weeks = String(weeks);
  wrap.append(el("div", "muted small cal-range", t.calendar.range(weeks)));
  const grid = el("div", "cal");
  grid.style.gridTemplateColumns = `${LABEL_COLUMN}px repeat(${weeks}, ${CELL}px)`;
  for (const m of g.monthLabels) {
    const label = el("span", "muted cal-month", t.monthName(m.month));
    label.style.gridColumn = `${m.column + 2} / span 3`;
    label.style.gridRow = "1";
    grid.append(label);
  }
  t.weekdays.forEach((w, r) => {
    const label = el("span", "muted cal-day", w);
    label.style.gridColumn = "1";
    label.style.gridRow = String(r + 2);
    grid.append(label);
  });
  g.columns.forEach((column, c) =>
    column.forEach((cell, r) => {
      const i = el("i", `lv${cell.level}${cell.today ? " today" : ""}${cell.future ? " future" : ""}`);
      i.style.gridColumn = String(c + 2);
      i.style.gridRow = String(r + 2);
      if (!cell.future) {
        const when = dayText(cell.date, s.language);
        i.title = cell.day
          ? `${when} ${formatTokens(cell.day.tokens)} ${moneyShort(cell.day.cost, s.language, s.currency)}${cell.day.hasUnpriced ? "*" : ""}`
          : `${when} ${t.calendar.noUsage}`;
      }
      grid.append(i);
    }),
  );
  wrap.append(grid);
  return wrap;
}
