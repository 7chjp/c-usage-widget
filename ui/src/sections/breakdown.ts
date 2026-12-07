import type { PeriodView, Snapshot } from "../types";
import { viewOf, type Handlers, type UiState } from "../handlers";
import { dict, formatTokens, monthDayText, moneyShort, percentText, shortDateTime } from "../i18n";
import { el } from "../dom";
import { BREAKDOWN_TABS, LIST_LIMITS, LIST_SORTS, PERIODS, PROJECT_TIE, SESSION_SORTS, logNoteFrom, sessionTabIndex, sortedTop, withPeriod } from "../view";
import { headWithControl, listLimitSelect, listSortSelect, logNote, periodSwitch, tabBar } from "./controls";
import { modelTable } from "./models";
import { listRow, metaLine, sessionsBody, tableCaption } from "./sessions";

function modelsBody(p: PeriodView, s: Snapshot, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const wrap = el("div", "models");
  wrap.append(modelTable(p.modelRoles, s, h));
  // 第2版の「使い方の内訳」のうち、サブエージェントの割合は表の Sub の小計に吸収し、長い文脈だけを1行で残す
  wrap.append(el("div", "muted small hint", t.breakdown.longContext(percentText(p.mix.longContextShare))));
  return wrap;
}

/**
 * プロジェクトを選んだ並べ方で選んだ件数だけ出す一覧にし、選んだプロジェクトのモデル×役割を下に出す。
 * 1行目に番号と名前、2行目にトークンと金額
 */
function projectsBody(p: PeriodView, s: Snapshot, ui: UiState, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const wrap = el("div", "projects");
  const shown = sortedTop(p.projects, s.projectSort, s.listLimit, PROJECT_TIE);
  if (shown.length === 0) return wrap;
  const i = sessionTabIndex(ui.projectTab, shown.length);
  const list = el("div", "session-list");
  list.setAttribute("role", "tablist");
  shown.forEach((x, k) => {
    const cost = `${moneyShort(x.cost, s.language, s.currency)}${x.hasUnpriced ? "*" : ""}`;
    // 左には最後に応答した日時を出す
    const meta = metaLine(shortDateTime(x.lastAt, s.language), [formatTokens(x.tokens), cost]);
    list.append(listRow(k + 1, x.name ?? t.unknown, k === i, meta, () => h.onUi({ ...ui, projectTab: k })));
  });
  wrap.append(list, tableCaption(t.breakdown.of(i + 1)), modelTable(shown[i].modelRoles, s, h));
  return wrap;
}

/** 内訳の欄。期間は欄に1つで、3つのタブで共有する */
export function breakdownSection(s: Snapshot, ui: UiState, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const view = viewOf(s);
  const p = s.stats.periods[s.periods.breakdown];
  const sec = el("section", "breakdown");
  const sw = periodSwitch(PERIODS, s.periods.breakdown, t, (next) =>
    h.onView({ ...view, periods: withPeriod(s.periods, "breakdown", next) }),
  );
  sec.append(headWithControl(t.section.breakdown, sw));
  const from = logNoteFrom(p.from, s.stats.logStart);
  if (from) sec.append(logNote(t.logFrom(monthDayText(from, s.language))));
  const tab = s.tabs.breakdown;
  // 並べ方と件数の選択は会話とプロジェクトのタブだけ、タブの行の右端に出す。2つは組にして折り返す
  let controls: HTMLElement | null = null;
  if (tab === "sessions" || tab === "projects") {
    controls = el("div", "list-controls");
    controls.append(
      tab === "sessions"
        ? listSortSelect(SESSION_SORTS, s.sessionSort, t, (next) => h.onView({ ...view, sessionSort: next }))
        : listSortSelect(LIST_SORTS, s.projectSort, t, (next) => h.onView({ ...view, projectSort: next })),
      listLimitSelect(LIST_LIMITS, s.listLimit, t, h.onListLimit),
    );
  }
  sec.append(tabBar(BREAKDOWN_TABS, t.breakdown.tab, tab, (next) => h.onView({ ...view, tabs: { ...s.tabs, breakdown: next } }), controls));
  if (s.usage.scannedAt === null) {
    sec.append(el("div", "muted small", t.scanning));
    return sec;
  }
  if (p.modelRoles.length === 0) {
    sec.append(el("div", "muted small", t.noUsage));
    return sec;
  }
  sec.append(tab === "models" ? modelsBody(p, s, h) : tab === "projects" ? projectsBody(p, s, ui, h) : sessionsBody(p, s, ui, h));
  return sec;
}
