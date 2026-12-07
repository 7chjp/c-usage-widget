import type { Snapshot } from "../types";
import { dict } from "../i18n";
import { el } from "../dom";

/**
 * 説明の1行を箇条書きの1項目にする。**語** は太字、`語` はコードの体裁にする（HTML は使わず、文字は textContent で入れる）
 */
function richLine(line: string): HTMLElement {
  const li = el("li", "help-line");
  for (const part of line.split(/(\*\*[^*]+\*\*|`[^`]+`)/)) {
    if (!part) continue;
    if (part.startsWith("**")) li.append(el("strong", "", part.slice(2, -2)));
    else if (part.startsWith("`")) li.append(el("code", "", part.slice(1, -1)));
    else li.append(document.createTextNode(part));
  }
  return li;
}

/** 使い方の画面。見出しと箇条書きを並べる。設定メニューと同じ箱で、フッターに出す */
export function helpView(s: Snapshot): HTMLElement {
  const d = dict(s.language);
  // 自動更新の間隔は設定の値をそのまま文にする
  const t = d.help(d.menu.every(s.logIntervalSecs), d.menu.every(s.quotaIntervalSecs));
  const box = el("div", "help-view");
  box.append(el("div", "help-title", t.head));
  for (const item of t.items) {
    const block = el("div", "help-item");
    block.append(el("div", "help-head", item.head));
    const list = el("ul", "help-list");
    for (const line of item.lines) list.append(richLine(line));
    block.append(list);
    box.append(block);
  }
  return box;
}
