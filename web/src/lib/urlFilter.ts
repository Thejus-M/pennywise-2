import type { Pick } from './categories';
import { kindList } from './more-filters';
// Filters in the URL (TR11): the Transactions filter as a query string, so
// a link, a bookmark and the back button keep it.

/* eslint-disable @typescript-eslint/no-explicit-any */

const CHOICES: Record<string, string[]> = {
	dir: ['in', 'out'],
	tracked: ['tracked', 'untracked', 'tosync'],
	transfers: ['only', 'hide'],
	bill: ['has', 'none'],
	pending: ['only', 'hide'],
	refund: ['linked', 'needs'],
	ai: ['only'],
	shared: ['yes', 'no'],
	note: ['yes', 'no'],
	trip: ['yes', 'no']
};
const DATE = /^\d{4}-\d{2}-\d{2}$/;
const MONTH = /^(\d{4}-(0[1-9]|1[0-2])|30d)$/;

/** Only the parts that differ from the default go in. */
export function filterToQuery(f: any, category: Pick[] | string = '', subcategory = ''): string {
	const p = new URLSearchParams();
	if (f.q) p.set('q', f.q);
	for (const k of Object.keys(CHOICES)) if (f[k] && f[k] !== 'any') p.set(k, f[k]);
	if (kindList(f.kinds).length) p.set('kinds', kindList(f.kinds).join(','));
	if (f.accounts?.length) p.set('acct', [...f.accounts].sort().join(','));
	if (f.min != null) p.set('min', String(f.min));
	if (f.max != null) p.set('max', String(f.max));
	if (f.month) p.set('month', f.month);
	else {
		if (f.from) p.set('from', f.from);
		if (f.to) p.set('to', f.to);
	}
	const picks: Pick[] = typeof category === 'string' ? (category ? [{ c: category, s: subcategory }] : []) : category;
	// One `cat` per pick; `sub` lines up by position ('' = the whole category).
	for (const k of picks) p.append('cat', k.c);
	if (picks.some((k) => k.s)) for (const k of picks) p.append('sub', k.s);
	return p.toString();
}

/** The filter a query string asks for, on top of `base` (the default
 *  filter). Unknown or broken values are dropped. null: nothing in it. */
export function queryToFilter(params: URLSearchParams, base: any, accountKeys: string[]): { filter: any; category: string; subcategory: string; picks: Pick[] } | null {
	const keys = ['q', 'acct', 'min', 'max', 'month', 'from', 'to', 'cat', 'kinds', ...Object.keys(CHOICES)];
	if (!keys.some((k) => params.has(k))) return null;
	const f = JSON.parse(JSON.stringify(base));
	const q = params.get('q');
	if (q) f.q = q.slice(0, 200);
	for (const [k, ok] of Object.entries(CHOICES)) {
		const v = params.get(k);
		if (v && ok.includes(v)) f[k] = v;
	}
	const kinds = kindList(params.get('kinds'));
	if (kinds.length) f.kinds = kinds.join(',');
	const acct = params.get('acct');
	// No accounts known yet (a cold load before the data is in): keep them all.
	if (acct) f.accounts = acct.split(',').filter((a) => a && (accountKeys.length === 0 || accountKeys.includes(a)));
	for (const k of ['min', 'max']) {
		const v = Number(params.get(k));
		if (params.has(k) && Number.isFinite(v) && v > 0) f[k] = v;
	}
	const month = params.get('month') ?? '';
	if (MONTH.test(month)) f.month = month;
	else {
		const from = params.get('from') ?? '';
		const to = params.get('to') ?? '';
		if (DATE.test(from)) f.from = from;
		if (DATE.test(to)) f.to = to;
	}
	const cats = params.getAll('cat');
	const subs = params.getAll('sub');
	const picks: Pick[] = [];
	cats.slice(0, 40).forEach((c, i) => {
		const k = { c: c.slice(0, 80), s: (subs[i] ?? '').slice(0, 80) };
		if (k.c && !picks.some((p) => p.c === k.c && p.s === k.s)) picks.push(k);
	});
	const category = picks[0]?.c ?? '';
	return { filter: f, category, subcategory: picks[0]?.s ?? '', picks };
}

/** Two query strings ask for the same thing: same parameters, any order,
 *  with or without the leading "?". */
export function sameQuery(a: string, b: string): boolean {
	const norm = (s: string) => {
		const p = new URLSearchParams(s.replace(/^\?/, ''));
		p.sort();
		return p.toString();
	};
	return norm(a) === norm(b);
}
