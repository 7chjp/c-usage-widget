import type { Cur, Lang, Money, Pace, WindowKind } from "./types";
import type { Dict } from "./i18n/dict";
import { EN } from "./i18n/en";
import { JA } from "./i18n/ja";

export function dict(lang: Lang): Dict {
  return lang === "en" ? EN : JA;
}

export function groupThousands(n: number): string {
  return String(Math.trunc(n)).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
}

/** 単位ごとの値が10未満なら小数第1位まで（.0 は付けない）、10以上は整数 */
function withUnit(v: number, suffix: string): string {
  if (v < 10) {
    const t = v.toFixed(1);
    return `${t.endsWith(".0") ? t.slice(0, -2) : t}${suffix}`;
  }
  return `${groupThousands(Math.round(v))}${suffix}`;
}

export function formatTokens(n: number): string {
  if (n >= 1e9) return withUnit(n / 1e9, "B");
  if (n >= 1e6) return withUnit(n / 1e6, "M");
  if (n >= 1e3) return withUnit(n / 1e3, "K");
  return String(n);
}

/** 金額の目盛りの文字。日本語の円は「30万」「5,000」、英語の円は「¥300K」、ドルは「$2K」 */
export function axisMoneyText(v: number, lang: Lang, cur: Cur): string {
  if (cur === "usd") return `$${formatTokens(v)}`;
  if (lang === "ja") return v >= 10_000 ? withUnit(v / 10_000, "万") : groupThousands(v);
  return `¥${formatTokens(v)}`;
}

/** 日本語は「約29.3万円」「約3,000円」（0円だけは「約」を付けない）、英語は「¥292,500」。どちらも100円単位で四捨五入する */
export function jpyText(yen: number, lang: Lang): string {
  const abs = Math.abs(yen);
  const hundreds = Math.round(abs / 100) * 100;
  if (lang === "en") return `¥${groupThousands(hundreds)}`;
  if (hundreds >= 10_000) {
    const [whole, tenth] = (Math.round(abs / 1_000) / 10).toFixed(1).split(".");
    return `約${groupThousands(Number(whole))}.${tenth}万円`;
  }
  return hundreds === 0 ? "0円" : `約${groupThousands(hundreds)}円`;
}

export function usdText(usd: number): string {
  return usd < 10 ? `$${usd.toFixed(2)}` : `$${groupThousands(Math.round(usd))}`;
}

/** 主の通貨だけ。表の列、ツールチップ、今月の1行目に使う */
export function moneyShort(m: Money, lang: Lang, cur: Cur): string {
  return cur === "jpy" ? jpyText(m.jpy, lang) : usdText(m.usd);
}

/** 円のときはドルを括弧で併記する。ドルのときはドルだけ */
export function moneyText(m: Money, lang: Lang, cur: Cur): string {
  if (cur === "usd") return usdText(m.usd);
  const usd = usdText(m.usd);
  return lang === "ja" ? `${jpyText(m.jpy, lang)}（${usd}）` : `${jpyText(m.jpy, lang)} (${usd})`;
}

export function percentText(share: number): string {
  return `${Math.round(share * 100)}%`;
}

export function hm(d: Date): string {
  return `${d.getHours()}:${String(d.getMinutes()).padStart(2, "0")}`;
}

/** "2026-09-28" を現地の0時の Date に */
export function parseYmd(date: string): Date {
  const [y, m, d] = date.split("-").map(Number);
  return new Date(y, m - 1, d);
}

/** 現地の暦日を "2026-09-28" に */
export function ymd(d: Date): string {
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, "0")}-${String(d.getDate()).padStart(2, "0")}`;
}

export function dateTimeText(d: Date, lang: Lang): string {
  const t = dict(lang);
  return t.dateTime(d.getMonth() + 1, d.getDate(), t.weekdays[d.getDay()], hm(d));
}

/** 会話の開始時刻「9/27 14:05」「Sep 27 14:05」 */
export function shortDateTime(iso: string, lang: Lang): string {
  const d = new Date(iso);
  return `${dict(lang).monthDay(d.getMonth() + 1, d.getDate())} ${hm(d)}`;
}

/**
 * 会話の期間。「9/15〜10/3 18:21」の形で、始めた日から最後に応答した日時まで。
 * 同じ日のうちなら「10/3 10:43〜15:43」。英語は「Sep 15 – Oct 3 18:21」
 */
export function periodText(startIso: string, lastIso: string, lang: Lang): string {
  const t = dict(lang);
  const a = new Date(startIso);
  const b = new Date(lastIso);
  const sameDay = a.toDateString() === b.toDateString();
  if (sameDay) return `${t.monthDay(b.getMonth() + 1, b.getDate())} ${t.range(hm(a), hm(b))}`;
  return t.range(t.monthDay(a.getMonth() + 1, a.getDate()), shortDateTime(lastIso, lang));
}

/** 「9/28（月）」「Sep 28 (Mon)」 */
export function dayText(date: string, lang: Lang): string {
  const d = parseYmd(date);
  const t = dict(lang);
  return t.day(d.getMonth() + 1, d.getDate(), t.weekdays[d.getDay()]);
}

/** 「9/1」「Sep 1」 */
export function monthDayText(date: string, lang: Lang): string {
  const d = parseYmd(date);
  return dict(lang).monthDay(d.getMonth() + 1, d.getDate());
}

/** グラフの下の短い日付。両言語とも「9/22」 */
export function shortDate(date: string): string {
  const [, m, d] = date.split("-").map(Number);
  return `${m}/${d}`;
}

export function weekdayOf(date: string, lang: Lang): string {
  return dict(lang).weekdays[parseYmd(date).getDay()];
}

/** "2026-09" を「9月」「Sep」に */
export function monthName(month: string, lang: Lang): string {
  return dict(lang).monthName(Number(month.split("-")[1]));
}

/**
 * 月ごとの棒の名前。棒が2つの暦年にまたがるときだけ、最初の棒と1月の棒に年を付ける（「2025/10」「Oct 2025」）。
 * months は棒の月（"2026-09"）を古い順に並べたもの
 */
export function monthBarLabel(months: string[], index: number, lang: Lang): string {
  const month = months[index] as string;
  const [year, mm] = month.split("-");
  const spansYears = new Set(months.map((m) => m.split("-")[0])).size > 1;
  if (!spansYears || (index !== 0 && mm !== "01")) return monthName(month, lang);
  return lang === "ja" ? `${year}/${Number(mm)}` : `${monthName(month, lang)} ${year}`;
}

/** statusline の値の「最終更新 ○分前」。1分未満は「たった今」、1時間以上は時間、1日以上は日 */
export function updatedAgoText(iso: string, lang: Lang, now: Date = new Date()): string {
  const t = dict(lang).updatedAgo;
  const minutes = Math.max(0, Math.floor((now.getTime() - new Date(iso).getTime()) / 60_000));
  if (minutes < 1) return t.justNow;
  if (minutes < 60) return t.minutes(minutes);
  if (minutes < 1440) return t.hours(Math.floor(minutes / 60));
  return t.days(Math.floor(minutes / 1440));
}

/** 24時間未満は時と分、以上は日と時 */
export function countdownText(iso: string, lang: Lang, now: Date = new Date()): string {
  const minutes = Math.max(0, Math.floor((new Date(iso).getTime() - now.getTime()) / 60_000));
  return dict(lang).duration(Math.floor(minutes / 1440), Math.floor((minutes % 1440) / 60), minutes % 60);
}

/** 5時間枠は「あと2時間19分（3:09）」、それ以外の枠は「9/30(水) 20:59 あと2日20時間」 */
export function resetText(kind: WindowKind, iso: string, lang: Lang, now: Date = new Date()): string {
  const d = new Date(iso);
  const t = dict(lang);
  if (d <= now) return t.resetSoon;
  const left = countdownText(iso, lang, now);
  return kind === "fiveHour" ? t.resetFive(left, hm(d)) : t.resetLater(dateTimeText(d, lang), left);
}

export function paceText(p: Pace, lang: Lang, now: Date = new Date()): { text: string; level: "ok" | "warn" | "none" } {
  const t = dict(lang);
  switch (p.status) {
    case "tooEarly":
      return { text: "", level: "none" };
    case "onTrack":
      return { text: t.paceOk, level: "ok" };
    case "willExhaust": {
      const d = new Date(p.exhaustAt);
      if (d <= now) return { text: t.paceReached, level: "warn" };
      return { text: t.paceExhaust(d.getMonth() + 1, d.getDate(), hm(d)), level: "warn" };
    }
  }
}
