import type { Snapshot, WindowView } from "../types";
import { dict, paceText, resetText, updatedAgoText } from "../i18n";
import { meter } from "../meters";
import { button, el, row } from "../dom";
import type { Handlers } from "../handlers";

/** 数字、バー、リング、ブロックは core の displayPercent を使い、色は level のクラスで決める */
function windowBlock(w: WindowView, s: Snapshot): HTMLElement {
  const t = dict(s.language);
  const b = el("div", `window lv-${w.level}`);
  b.append(row(t.windowLabel[w.kind], t.used(Math.round(w.displayPercent)), "row window-head"));
  if (w.resetsAt) b.append(el("div", "muted small reset", resetText(w.kind, w.resetsAt, s.language)));
  b.append(meter(s.theme, w.displayPercent));
  const pace = paceText(w.pace, s.language);
  if (pace.text) b.append(el("div", `pace ${pace.level}`, pace.text));
  return b;
}

/** 枠の欄。枠も問題の表示もない（取得しない設定など）ときは何も出さず、空の区切り線を残さない */
export function quotaSection(s: Snapshot, h: Handlers): HTMLElement | null {
  const t = dict(s.language);
  if (!s.showQuota) return null;
  // 読み取りがオフで statusLine の値もないときは、空の欄ではなく理由と次の手を出す
  if (!s.useLoginToken && s.quota.windows.length === 0 && s.quota.issue === "noStatuslineData") {
    const box = el("section", "quota quota-off");
    box.append(
      el("p", "small", t.quotaOff.text),
      (() => {
        const actions = el("div", "quota-off-actions");
        actions.append(button("current", t.quotaOff.hide, () => h.onShowQuota(false)), button("", t.quotaOff.enable, () => h.onUseLoginToken(true)));
        return actions;
      })(),
    );
    return box;
  }
  if (s.quota.windows.length === 0 && !s.quota.issue) return null;
  const sec = el("section", `quota${s.quota.issue && s.quota.windows.length ? " stale" : ""}`);
  const grid = el("div", "windows");
  for (const w of s.quota.windows) grid.append(windowBlock(w, s));
  sec.append(grid);
  // statusline の値は Claude Code が通信したときだけ更新されるので、いつの値かを必ず出す。モデル別の週枠は届かないので出ない
  if (s.quota.source === "statusline" && s.quota.fetchedAt) {
    sec.append(el("div", "muted small statusline-age", updatedAgoText(s.quota.fetchedAt, s.language, new Date(s.generatedAt))));
  }
  if (s.quota.issue) sec.append(el("div", "issue", t.issue[s.quota.issue]));
  return sec;
}
