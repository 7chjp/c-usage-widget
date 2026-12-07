import { describe, expect, test } from "bun:test";
import {
  axisMoneyText,
  dateTimeText,
  dayText,
  monthBarLabel,
  formatTokens,
  jpyText,
  moneyShort,
  moneyText,
  paceText,
  resetText,
  shortDateTime,
  usdText,
  periodText,
  updatedAgoText,
} from "./i18n";
import { EN } from "./i18n/en";
import { JA } from "./i18n/ja";

describe("日本語の円の丸め（第2版の format_jpy と同じ例）", () => {
  test.each([
    [0, "0円"],
    [149, "約100円"],
    [1_500, "約1,500円"],
    [3_000, "約3,000円"],
    [9_940, "約9,900円"],
    [9_960, "約1.0万円"],
    [289_500, "約29.0万円"],
    [292_500, "約29.3万円"],
    [1_234_567, "約123.5万円"],
    [16_644_000, "約1,664.4万円"],
  ])("%p 円は %s", (yen, want) => {
    expect(jpyText(yen, "ja")).toBe(want);
  });
});

describe("英語の円は万を使わず100円単位で桁区切り", () => {
  test.each([
    [0, "¥0"],
    [149, "¥100"],
    [9_960, "¥10,000"],
    [292_500, "¥292,500"],
    [1_234_567, "¥1,234,600"],
  ])("%p 円は %s", (yen, want) => {
    expect(jpyText(yen, "en")).toBe(want);
  });
});

describe("言語と通貨の組み合わせ（設計書の表。auto は Rust 側で jpy か usd に解決済み）", () => {
  const m = { usd: 1950, jpy: 292_500 };
  test.each([
    ["ja", "jpy", "約29.3万円（$1,950）"],
    ["ja", "usd", "$1,950"],
    ["en", "usd", "$1,950"],
    ["en", "jpy", "¥292,500 ($1,950)"],
  ] as const)("%s + %s", (lang, cur, want) => {
    expect(moneyText(m, lang, cur)).toBe(want);
  });

  test("主の通貨だけを出す形", () => {
    expect(moneyShort(m, "ja", "jpy")).toBe("約29.3万円");
    expect(moneyShort(m, "en", "jpy")).toBe("¥292,500");
    expect(moneyShort(m, "ja", "usd")).toBe("$1,950");
    expect(moneyShort({ usd: 13.4, jpy: 2_010 }, "en", "usd")).toBe("$13");
  });

  test("10ドル未満はセントまで", () => {
    expect(usdText(5.5)).toBe("$5.50");
    expect(usdText(1950)).toBe("$1,950");
  });
});

describe("日付の書式", () => {
  test("日時は ja が 9/30（水） 21:00、en が Sep 30 (Wed) 21:00", () => {
    const d = new Date(2026, 8, 30, 21, 0);
    expect(dateTimeText(d, "ja")).toBe("9/30（水） 21:00");
    expect(dateTimeText(d, "en")).toBe("Sep 30 (Wed) 21:00");
  });

  test("日は ja が 9/28（月）、en が Sep 28 (Mon)", () => {
    expect(dayText("2026-09-28", "ja")).toBe("9/28（月）");
    expect(dayText("2026-09-28", "en")).toBe("Sep 28 (Mon)");
  });

  test("会話の開始時刻", () => {
    const iso = new Date(2026, 8, 27, 14, 5).toISOString();
    expect(shortDateTime(iso, "ja")).toBe("9/27 14:05");
    expect(shortDateTime(iso, "en")).toBe("Sep 27 14:05");
  });

  test("曜日の名前", () => {
    expect(EN.weekdays).toEqual(["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"]);
    expect(JA.weekdays.join("")).toBe("日月火水木金土");
  });
});

describe("リセットとペース", () => {
  const now = new Date(2026, 8, 28, 0, 50);

  test("5時間枠と週次枠の残り時間", () => {
    const five = new Date(2026, 8, 28, 3, 9).toISOString();
    const week = new Date(2026, 8, 30, 20, 59).toISOString();
    expect(resetText("fiveHour", five, "ja", now)).toBe("あと2時間19分（3:09）");
    expect(resetText("fiveHour", five, "en", now)).toBe("in 2h 19m (3:09)");
    expect(resetText("sevenDay", week, "ja", now)).toBe("9/30（水） 20:59 あと2日20時間");
    expect(resetText("sevenDay", week, "en", now)).toBe("Sep 30 (Wed) 20:59, in 2d 20h");
    expect(resetText("sevenDay", new Date(2026, 8, 27).toISOString(), "en", now)).toBe("Resets soon");
  });

  test("尽きる見込みの時刻", () => {
    const p = { status: "willExhaust" as const, projectedPercent: 140, exhaustAt: new Date(2026, 8, 29, 14, 30).toISOString() };
    expect(paceText(p, "ja", now)).toEqual({ text: "このペースだと 9/29 14:30 ごろに尽きる見込み", level: "warn" });
    expect(paceText(p, "en", now)).toEqual({ text: "At this pace it runs out around Sep 29 14:30", level: "warn" });
  });
});

describe("トークン量", () => {
  test.each([
    [0, "0"],
    [950, "950"],
    [1_500, "1.5K"],
    [750_000, "750K"],
    [1_500_000, "1.5M"],
    [4_200_000, "4.2M"],
    [5_000_000, "5M"],
    [60_000_000, "60M"],
    [276_000_000, "276M"],
    [1_500_000_000, "1.5B"],
    [2_000_000_000, "2B"],
  ])("%p は %s", (n, want) => {
    expect(formatTokens(n)).toBe(want);
  });
});

describe("金額の目盛りの文字", () => {
  test.each([
    [300_000, "ja", "jpy", "30万"],
    [150_000, "ja", "jpy", "15万"],
    [15_000, "ja", "jpy", "1.5万"],
    [5_000, "ja", "jpy", "5,000"],
    [0, "ja", "jpy", "0"],
    [300_000, "en", "jpy", "¥300K"],
    [2_000, "ja", "usd", "$2K"],
    [1_500, "en", "usd", "$1.5K"],
    [0, "en", "usd", "$0"],
  ] as const)("%p（%s、%s）は %s", (v, lang, cur, want) => {
    expect(axisMoneyText(v, lang, cur)).toBe(want);
  });
});

describe("使用済みの文", () => {
  test("日本語は「75% 使用済み」、英語は「75% used」", () => {
    expect(JA.used(75)).toBe("75% 使用済み");
    expect(EN.used(75)).toBe("75% used");
  });
});

describe("会話の期間", () => {
  test("日をまたぐと始めた日から最後の応答の日時まで、同じ日なら時刻の範囲", () => {
    const start = new Date(2026, 8, 15, 14, 59).toISOString();
    expect(periodText(start, new Date(2026, 9, 3, 18, 21).toISOString(), "ja")).toBe("9/15〜10/3 18:21");
    expect(periodText(new Date(2026, 9, 3, 10, 43).toISOString(), new Date(2026, 9, 3, 15, 43).toISOString(), "ja")).toBe("10/3 10:43〜15:43");
  });

  test("英語は全角の波線ではなく en dash でつなぐ", () => {
    const start = new Date(2026, 8, 15, 14, 59).toISOString();
    expect(periodText(start, new Date(2026, 9, 3, 18, 21).toISOString(), "en")).toBe("Sep 15 – Oct 3 18:21");
    expect(periodText(new Date(2026, 9, 3, 10, 43).toISOString(), new Date(2026, 9, 3, 15, 43).toISOString(), "en")).toBe("Oct 3 10:43 – 15:43");
  });
});

describe("月ごとの棒の名前", () => {
  const span = ["2025-10-05", "2025-11-01", "2025-12-01", "2026-01-01", "2026-02-01"];
  test("2つの暦年にまたがるときは、最初の棒と1月に年を付ける", () => {
    expect(span.map((_, i) => monthBarLabel(span, i, "ja"))).toEqual(["2025/10", "11月", "12月", "2026/1", "2月"]);
    expect(span.map((_, i) => monthBarLabel(span, i, "en"))).toEqual(["Oct 2025", "Nov", "Dec", "Jan 2026", "Feb"]);
  });
  test("1つの年に収まるときは年を付けない", () => {
    const one = ["2026-01-01", "2026-02-01"];
    expect(monthBarLabel(one, 0, "ja")).toBe("1月");
    expect(monthBarLabel(one, 1, "en")).toBe("Feb");
  });
});

describe("updatedAgoText（statusline の最終更新）", () => {
  const now = new Date("2026-12-06T12:00:00Z");
  const ago = (min: number) => new Date(now.getTime() - min * 60_000).toISOString();
  test("1分未満はたった今、以降は分、時間、日", () => {
    expect(updatedAgoText(ago(0.5), "ja", now)).toBe("最終更新 たった今");
    expect(updatedAgoText(ago(1), "ja", now)).toBe("最終更新 1分前");
    expect(updatedAgoText(ago(59), "ja", now)).toBe("最終更新 59分前");
    expect(updatedAgoText(ago(60), "ja", now)).toBe("最終更新 1時間前");
    expect(updatedAgoText(ago(1440 * 2 + 5), "ja", now)).toBe("最終更新 2日前");
  });
  test("英語と、未来の時刻（時計のずれ）は0分扱い", () => {
    expect(updatedAgoText(ago(7), "en", now)).toBe("Updated 7 min ago");
    expect(updatedAgoText(ago(-3), "en", now)).toBe("Updated just now");
  });
});

describe("D21 の注記", () => {
  test("Advisor の説明は使い方の項目にあり、金額の説明には Advisor を重ねない", () => {
    const text = (d: typeof JA) => d.help("1分", "5分").items.flatMap((i) => [i.head, ...i.lines]).join("\n");
    expect(text(JA)).toContain("トークンと金額に Advisor の消費は含みません");
    expect(text(JA)).toContain("5時間・週の枠の％には含まれています");
    expect(text(EN)).toContain("Tokens and costs do not include Advisor usage");
    expect(text(EN)).toContain("included in the 5-hour and weekly");
    expect(JA.money.excludes).not.toContain("アドバイザー");
    expect(EN.money.excludes).not.toContain("dvisor");
  });
});
