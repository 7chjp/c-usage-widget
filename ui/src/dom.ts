export function el<K extends keyof HTMLElementTagNameMap>(tag: K, cls?: string, text?: string): HTMLElementTagNameMap[K] {
  const e = document.createElement(tag);
  if (cls) e.className = cls;
  if (text !== undefined) e.textContent = text;
  return e;
}

export function row(left: string, right: string, cls = "row"): HTMLElement {
  const r = el("div", cls);
  r.append(el("span", "left", left), el("span", "right", right));
  return r;
}

export function button(cls: string, text: string, onClick: () => void, title?: string): HTMLButtonElement {
  const b = el("button", cls, text);
  b.type = "button";
  if (title) b.title = title;
  b.addEventListener("click", onClick);
  return b;
}

/** ドロップダウン。value は文字列なので、選んだ項目から元の型の値を引き直す */
export function selectBox<T extends string | number>(items: { value: T; label: string }[], current: T, onPick: (v: T) => void): HTMLSelectElement {
  const sel = el("select", "select");
  for (const it of items) {
    const o = document.createElement("option");
    o.value = String(it.value);
    o.textContent = it.label;
    o.selected = it.value === current;
    sel.append(o);
  }
  sel.addEventListener("change", () => {
    const hit = items.find((it) => String(it.value) === sel.value);
    if (hit) onPick(hit.value);
  });
  return sel;
}
