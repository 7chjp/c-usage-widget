import type { Snapshot } from "../types";
import { viewOf, type Handlers } from "../handlers";
import { dict, monthDayText } from "../i18n";
import { el } from "../dom";
import { ACTIVITY_TABS, activityPeriodChoice, hourlyPeriod, logNoteFrom, withPeriod } from "../view";
import { headWithControl, logNote, periodSwitch, tabBar } from "./controls";
import { tokenChart } from "./tokens";
import { calendarBody } from "./calendar";
import { heatmapBody } from "./heatmap";

const EMPTY_HEATMAP: number[][] = Array.from({ length: 7 }, () => new Array<number>(24).fill(0));

/**
 * 使い方の推移の欄。タブ（日別、稼働マス、時間帯）で選んだ図を1つだけ出す。
 * 期間は日別と時間帯で別々に持ち、稼働マスでは切り替えを隠す
 */
export function activitySection(s: Snapshot, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const view = viewOf(s);
  const tab = s.tabs.activity;
  const choice = activityPeriodChoice(tab, s.periods);
  const sw = choice
    ? periodSwitch(choice.choices, choice.current, t, (p) => h.onView({ ...view, periods: withPeriod(s.periods, choice.slot, p) }))
    : null;
  const sec = el("section", "activity");
  sec.append(headWithControl(t.section.activity, sw));
  const hourly = hourlyPeriod(s.periods.hourly);
  if (tab === "hourly") {
    // 時間帯はログの応答から計算するので、ログより古い期間には注記を出す（日別は daily.json を使うので出さない）
    const from = logNoteFrom(s.stats.periods[hourly].from, s.stats.logStart);
    if (from) sec.append(logNote(t.logFrom(monthDayText(from, s.language))));
  }
  sec.append(tabBar(ACTIVITY_TABS, t.activity.tab, tab, (next) => h.onView({ ...view, tabs: { ...s.tabs, activity: next } })));
  if (tab === "calendar") {
    sec.append(calendarBody(s));
  } else if (tab === "hourly") {
    sec.append(s.usage.scannedAt === null ? el("div", "muted small", t.scanning) : heatmapBody(s.stats.heatmaps[hourly] ?? EMPTY_HEATMAP, t));
  } else {
    sec.append(tokenChart(s.stats.periods[s.periods.daily], s.periods.daily, s));
  }
  return sec;
}
