import type { Money, Snapshot } from "../types";
import { axisMoneyText, dict, monthDayText, monthName, moneyShort, moneyText } from "../i18n";
import { el } from "../dom";
import { headWithControl } from "./controls";
import { moneyAxisTop } from "../scale";

/** 横棒の1本分 */
interface BarItem {
  month: string;
  from: string;
  partial: boolean;
  amount: Money;
  partlyUnpriced: boolean;
}

function rule(): HTMLElement {
  return el("div", "rule");
}

/** 月の名前。ログが月の途中からの月は開始日（8/15〜）を小さく添える */
function monthLabel(x: BarItem, s: Snapshot): HTMLElement {
  const t = dict(s.language);
  const label = el("span", "hist-label small");
  label.append(el("span", "", monthName(x.month, s.language)));
  if (x.partial) label.append(el("span", "muted from", t.money.from(monthDayText(x.from, s.language))));
  return label;
}

/**
 * 月ごとの横棒。選んでいる通貨の数値で、0を起点に、上端は切りのいい数字（すべて0なら円は1万、ドルは100）。
 * 月の途中からの月は棒を薄くする。下に 0、中間、上端の目盛りを出す
 */
function monthBars(title: string, items: BarItem[], s: Snapshot, total: { label: string; amount: Money; title: string } | null): HTMLElement {
  const L = s.language;
  const C = s.currency;
  const pick = (m: Money) => (C === "jpy" ? m.jpy : m.usd);
  const top = moneyAxisTop(Math.max(0, ...items.map((x) => pick(x.amount))), C === "jpy" ? 10_000 : 100);
  const wrap = el("div", "history");
  wrap.append(el("div", "muted small", title));
  const grid = el("div", "hist");
  for (const x of items) {
    const v = pick(x.amount);
    const track = el("div", `hist-track${x.partial ? " partial" : ""}`);
    const fill = el("i");
    fill.style.width = `${v > 0 ? Math.max(1, (v / top) * 100) : 0}%`;
    track.append(fill);
    const amountEl = amountCell(x.amount, s, "small");
    if (x.partlyUnpriced) {
      // * は金額の右の余白に置き、数字の右端をほかの行とそろえる。意味はマウスを置くと出す
      amountEl.append(el("span", "star", "*"));
      amountEl.title = dict(L).money.unpricedNote;
    }
    grid.append(monthLabel(x, s), track, amountEl);
  }
  const axis = el("div", "hist-axis");
  for (const frac of [0, 0.5, 1]) axis.append(el("span", "muted", axisMoneyText(top * frac, L, C)));
  grid.append(el("span"), axis, el("span"));
  if (total) {
    // 合計は計算式のように、金額の列の上に線を引く
    const label = el("span", "sum-label", total.label);
    const amount = amountCell(total.amount, s, "sum");
    amount.title = total.title;
    grid.append(label, amount);
  }
  wrap.append(grid);
  return wrap;
}

/** 金額の足し算。ドルと円をそれぞれ足す */
export function sumMoney(items: Money[]): Money {
  return items.reduce((a, m) => ({ usd: a.usd + m.usd, jpy: a.jpy + m.jpy }), { usd: 0, jpy: 0 });
}

/** 金額の列の1マス。数字は右にそろえ、ドルも含む正確な値はマウスを置くと出す */
export function amountCell(m: Money, s: Snapshot, cls: string, sign = ""): HTMLElement {
  const cell = el("span", `amount ${cls}`, `${sign}${moneyShort(m, s.language, s.currency)}`);
  cell.title = moneyText(m, s.language, s.currency);
  return cell;
}

/**
 * お金の欄。根拠（今月の API 換算額と月額）、月ごとの節約額の推移、その下に棒に出した月の合計を出す。
 * 総計は棒に出した月より前の記録があるときだけ出す。月額が分からないプランでは API 換算額と推移だけ
 */
export function moneySection(s: Snapshot): HTMLElement {
  const t = dict(s.language);
  const L = s.language;
  const C = s.currency;
  const m = s.stats.month;
  const sv = m.savings;
  const h = s.stats.savings;
  const sec = el("section", "money");
  sec.append(headWithControl(t.money.head(monthDayText(m.from, L)), m.hasUnpriced ? t.money.partlyUnpriced : ""));

  // 今月の計算。API 換算から月額を引いて節約額を出す。計算式のように金額の列の上に線を引く
  const calc = el("div", "calc");
  calc.append(el("span", "", t.money.api), amountCell(m.cost, s, ""));
  if (sv) {
    calc.append(el("span", "", t.money.monthlyFee(s.plan ?? t.money.planFallback)), amountCell(sv.monthly, s, "", "−"));
    // 月額に届かない月は、月ごとの棒と同じく0円にそろえる（棒は0で止めている）。足りない分は説明に出す
    const zero = { usd: 0, jpy: 0 };
    const net = amountCell(sv.ahead ? sv.diff : zero, s, "sum");
    net.title = sv.ahead ? t.money.excludes : `${t.money.shortfall(moneyShort(sv.diff, L, C))}\n${t.money.excludes}`;
    calc.append(el("span", "sum-label", t.money.net), net);
  }
  sec.append(calc);

  // 月ごとの推移と、その棒の合計
  if (h && h.months.length > 0) {
    // 新しい順に12か月まで。それより前は「総計」に含まれる
    const items = h.months.slice(0, 12).map((x) => ({ month: x.month, from: x.from, partial: x.partial, amount: x.saved, partlyUnpriced: x.hasUnpriced }));
    const oldest = items[items.length - 1].month;
    const total = { label: t.money.sumSince(monthName(oldest, L)), amount: sumMoney(items.map((x) => x.amount)), title: t.money.excludes };
    sec.append(rule(), monthBars(t.money.history, items, s, total));
    if (h.firstMonth < oldest) {
      const all = el("div", "calc");
      all.append(el("span", "", t.money.allTotal(monthName(h.firstMonth, L))), amountCell(h.allTotal, s, ""));
      sec.append(all);
    }
  } else if (s.stats.history.length > 0) {
    const items = s.stats.history.map((x) => ({ month: x.month, from: x.from, partial: x.partial, amount: x.cost, partlyUnpriced: x.hasUnpriced }));
    sec.append(rule(), monthBars(t.money.historyApi, items, s, null));
  }

  return sec;
}
