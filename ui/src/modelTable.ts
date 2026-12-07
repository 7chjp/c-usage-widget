import type { Money, ModelRoleView, ModelSort, Role, SortKey } from "./types";

/** ターン数の列を出すパネルの幅（論理 px）の下限 */
export const TURNS_MIN_WIDTH = 380;
/** 役割の並び。並べ替えても変えない */
export const ROLE_ORDER: Role[] = ["main", "subagent"];

/** 役割の小計の行と、その下に並べるモデルの行 */
export interface RoleGroup {
  role: Role;
  tokens: number;
  turns: number;
  /** 単価のある行の合計。単価のある行が1つもなければ null */
  cost: Money | null;
  /** 単価のある行の割合の合計。なければ null */
  share: number | null;
  /** 単価のない行を含む（金額に * を付ける） */
  partlyUnpriced: boolean;
  rows: ModelRoleView[];
}

/** ターン数の列が隠れているときに turns で並べる設定は、円換算の多い順として扱う（保存値は変えない） */
export function effectiveSort(sort: ModelSort, showTurns: boolean): ModelSort {
  return !showTurns && sort.key === "turns" ? { key: "cost", desc: true } : sort;
}

/** 列の見出しを押したときの次の並べ替え。同じ列なら逆順、別の列は数値なら多い順、モデルなら名前順から */
export function nextSort(current: ModelSort, key: SortKey): ModelSort {
  if (current.key === key) return { key, desc: !current.desc };
  return { key, desc: key !== "model" };
}

function valueOf(r: ModelRoleView, key: SortKey): number | string | null {
  switch (key) {
    case "model":
      return r.label;
    case "tokens":
      return r.tokens;
    case "cost":
      return r.cost?.usd ?? null;
    case "share":
      return r.share;
    case "turns":
      return r.turns;
  }
}

function cmp(a: number | string, b: number | string): number {
  if (typeof a === "number" && typeof b === "number") return a - b;
  const x = String(a);
  const y = String(b);
  return x < y ? -1 : x > y ? 1 : 0;
}

/** 値のない行（単価のない行の金額と割合）は向きによらず後ろ。同じ値はモデル名の順 */
export function compareRows(a: ModelRoleView, b: ModelRoleView, sort: ModelSort): number {
  const va = valueOf(a, sort.key);
  const vb = valueOf(b, sort.key);
  if (va === null || vb === null) return va === vb ? cmp(a.label, b.label) : va === null ? 1 : -1;
  const base = cmp(va, vb);
  const d = sort.desc ? -base : base;
  return d !== 0 ? d : cmp(a.label, b.label);
}

function sum(xs: number[]): number {
  return xs.reduce((a, b) => a + b, 0);
}

/** 役割ごとにまとめ、役割の中だけで並べ替える。行のない役割は出さない。渡した配列は変えない */
export function groupModelRoles(rows: ModelRoleView[], sort: ModelSort): RoleGroup[] {
  return ROLE_ORDER.map((role) => {
    const members = rows.filter((r) => r.role === role).sort((a, b) => compareRows(a, b, sort));
    const priced = members.flatMap((r) => (r.cost === null ? [] : [r.cost]));
    const shares = members.flatMap((r) => (r.share === null ? [] : [r.share]));
    return {
      role,
      tokens: sum(members.map((r) => r.tokens)),
      turns: sum(members.map((r) => r.turns)),
      cost: priced.length === 0 ? null : { usd: sum(priced.map((c) => c.usd)), jpy: sum(priced.map((c) => c.jpy)) },
      share: shares.length === 0 ? null : sum(shares),
      partlyUnpriced: priced.length < members.length,
      rows: members,
    };
  }).filter((g) => g.rows.length > 0);
}

/** サブ 計のトークン量を表全体のトークン量で割った値（第2版のサブエージェントの割合と同じ量） */
export function subagentTokenShare(groups: RoleGroup[]): number {
  const total = sum(groups.map((g) => g.tokens));
  const sub = groups.find((g) => g.role === "subagent")?.tokens ?? 0;
  return total === 0 ? 0 : sub / total;
}
