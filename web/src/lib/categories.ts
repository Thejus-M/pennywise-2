// One rule for the category filter: the list (store.filtered) and the counts
// in the category list use the same functions, so they always agree.
// A transfer between your own accounts has no category and is never in a
// category, not even Uncategorized. A row with no category is "No category";
// a row whose category is the word "Uncategorized" is "Other categories".

type Part = { category: string; subcategory: string; amount: number };
type Row = { category?: string; subcategory?: string; categoryParts?: Part[]; transferId?: string; transferSelf?: unknown };

export const UNCATEGORIZED = 'Uncategorized';
/** A row with nothing set. The filter has two tiles: this one, and the Uncategorized category. */
export const NO_CATEGORY = 'No category';
/** What a filter shows for it (the key above stays, so saved filters and counts still agree). */
export const UNCATEGORIZED_LABEL = 'Other categories';
/** Subcategory key for a row with no subcategory. */
export const NO_SUB = '(none)';

export const isTransferRow = (t: Row): boolean => !!(t.transferId || t.transferSelf);
export const catOf = (t: Row): string => t.category || NO_CATEGORY;
/** A payment with items in several categories is in each of them. */
const partsOf = (t: Row): Row[] => (t.categoryParts?.length ? t.categoryParts : [t]);
export const subOf = (t: Row): string => t.subcategory || NO_SUB;

/** True when row `t` is in category `c` (and subcategory `s`, '' = any). */
export function inCategory(t: Row, c: string, s = ''): boolean {
	if (!c) return true;
	if (isTransferRow(t)) return false;
	return partsOf(t).some((p) => catOf(p) === c && (!s || subOf(p) === s));
}

export function filterByCategory<T extends Row>(rows: T[], c: string, s = ''): T[] {
	return c ? rows.filter((t) => inCategory(t, c, s)) : rows;
}

/** One pick in the category filter: a category (`s` = '') or one of its subcategories. */
export type Pick = { c: string; s: string };

/** True when row `t` is in any pick (no picks: every row). Picks add up (OR). */
export const inPicks = (t: Row, picks: Pick[]): boolean => picks.length === 0 || picks.some((p) => inCategory(t, p.c, p.s));

export function filterByPicks<T extends Row>(rows: T[], picks: Pick[]): T[] {
	return picks.length ? rows.filter((t) => inPicks(t, picks)) : rows;
}

/** The picks after a click on category `c` (`s` = '') or on its subcategory `s`.
 *  A click on a picked item removes it. A subcategory click when the whole
 *  category is picked swaps the whole for that subcategory. */
export function togglePick(picks: Pick[], c: string, s = ''): Pick[] {
	const has = picks.some((p) => p.c === c && p.s === s);
	if (has) return picks.filter((p) => !(p.c === c && p.s === s));
	if (!s) return [...picks.filter((p) => p.c !== c), { c, s: '' }];
	return [...picks.filter((p) => !(p.c === c && p.s === '')), { c, s }];
}

export type CatCount = { name: string; n: number; subs: [string, number][] };

/** Row counts per category and subcategory, largest first. The current pick
 *  (`keep`, and its subcategory `keepSub`) is listed with 0 when no row has it. */
export function categoryCounts(rows: Row[], keep: Pick[] | string = '', keepSub = ''): CatCount[] {
	const by = new Map<string, { n: number; subs: Map<string, number> }>();
	const kept: Pick[] = typeof keep === 'string' ? (keep ? [{ c: keep, s: keepSub }] : []) : keep;
	for (const k of kept) {
		const e = by.get(k.c) ?? { n: 0, subs: new Map() };
		if (k.s) e.subs.set(k.s, 0);
		by.set(k.c, e);
	}
	for (const t of rows) {
		if (isTransferRow(t)) continue;
		const seen = new Set<string>();
		for (const p of partsOf(t)) {
			const k = catOf(p);
			const e = by.get(k) ?? { n: 0, subs: new Map() };
			if (!seen.has(k)) e.n++; // two subcategories of one category: one payment
			seen.add(k);
			const s = subOf(p);
			e.subs.set(s, (e.subs.get(s) ?? 0) + 1);
			by.set(k, e);
		}
	}
	return [...by.entries()]
		.map(([name, e]) => ({ name, n: e.n, subs: [...e.subs.entries()].sort((a, b) => b[1] - a[1]) }))
		.sort((a, b) => b.n - a.n);
}
