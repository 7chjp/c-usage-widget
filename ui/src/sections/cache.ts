import type { Money, Snapshot } from "../types";
import type { Handlers } from "../handlers";
import { viewOf } from "../handlers";
import { dict, formatTokens, monthDayText, percentText } from "../i18n";
import { el, row } from "../dom";
import { PERIODS, logNoteFrom, withPeriod } from "../view";
import { headWithControl, logNote, periodSwitch } from "./controls";
import { amountCell } from "./money";

/** 負の金額を、符号を別に出すための絶対値にする */
function absMoney(m: Money): Money {
  return { usd: Math.abs(m.usd), jpy: Math.abs(m.jpy) };
}

/**
 * キャッシュの欄。期間の命中率を細い棒で出し、その下にお金の欄と同じ計算の形で
 * 「読み出しの割引 − 書き込みの割増 = キャッシュの割引」を並べる
 */
export function cacheSection(s: Snapshot, h: Handlers): HTMLElement {
  const t = dict(s.language);
  const view = viewOf(s);
  const p = s.stats.periods[s.periods.cache];
  const c = p.cache;
  const sec = el("section", "cache");
  const sw = periodSwitch(PERIODS, s.periods.cache, t, (next) => h.onView({ ...view, periods: withPeriod(s.periods, "cache", next) }));
  sec.append(headWithControl(t.section.cache, sw));
  const from = logNoteFrom(p.from, s.stats.logStart);
  if (from) sec.append(logNote(t.logFrom(monthDayText(from, s.language))));
  if (s.usage.scannedAt === null) {
    sec.append(el("div", "muted small", t.scanning));
    return sec;
  }
  if (p.modelRoles.length === 0) {
    sec.append(el("div", "muted small", t.noUsage));
    return sec;
  }

  // 命中率。枠の使用率と取り違えないよう、メーターではなく月ごとの棒と同じ細い棒で出す
  const hit = el("div", "cache-meter");
  hit.title = t.cache.hitRateHint;
  hit.append(row(t.cache.hitRate, percentText(c.hitRate)));
  const track = el("div", "hist-track");
  const fill = el("i");
  fill.style.width = `${Math.round(c.hitRate * 100)}%`;
  track.append(fill);
  hit.append(track);
  sec.append(hit);
  const k = p.tokenKinds;
  sec.append(el("div", "muted small hint", t.cache.tokens(formatTokens(k.cacheRead), formatTokens(k.cacheWrite5m + k.cacheWrite1h))));

  // 計算。お金の欄と同じ並びで、結果の上に線を引く
  const calc = el("div", "calc");
  calc.append(el("span", "", t.cache.saved), amountCell(c.grossSaved, s, ""));
  calc.append(el("span", "", t.cache.premium), amountCell(c.writePremium, s, "", c.writePremium.usd > 0 ? "−" : ""));
  const negative = c.netSaved.usd < 0;
  const net = amountCell(absMoney(c.netSaved), s, "sum", negative ? "−" : "");
  // 計算の説明は結果の行のマウスオーバーに回す
  const netLabel = el("span", "sum-label", t.cache.net);
  netLabel.title = t.cache.formula;
  net.title = t.cache.formula;
  calc.append(netLabel, net);
  sec.append(calc);
  if (c.hasUnpriced) sec.append(el("div", "muted small hint", t.money.unpricedNote));
  return sec;
}
