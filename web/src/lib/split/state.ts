// The bill splitter's working state, as pure functions (the page only renders it).
// Same shape the widget saves as txn.split.detail: {people, items: [{line, people, mode, values}], overrides}.
// "You" is me. Every function returns a new draft; nothing is changed in place.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { cashewSplitToDetail, splitShares } from './maths';

export type Mode = 'even' | 'percent' | 'amount' | 'shares';
export type Line = { line: number; description: string; amount: number; qty?: number | null; rate?: number | null };
export type Tick = { line: number; people: string[]; mode: Mode; values: Record<string, number> };
export type Draft = { people: string[]; items: Tick[]; overrides: Record<string, number> };

const r2 = (n: number) => Math.round(n * 100) / 100;
const everyone = (d: Draft) => ['You', ...d.people];

/** The bill's lines: the linked receipt's items, else one "Whole bill" line for the paid amount. */
export function billLines(receipt: any, paid: number): Line[] {
	const items = (receipt?.items ?? []).filter((i: any) => Number(i.amount) > 0);
	if (items.length)
		return items.map((i: any) => ({ line: i.line, description: i.description || 'Item', amount: Number(i.amount), qty: i.qty, rate: i.rate }));
	return [{ line: 1, description: 'Whole bill', amount: Math.abs(paid) }];
}

/** The draft for a payment: its saved split, with a tick row for every line (a new line: everyone). */
export function load(split: any, lines: Line[]): Draft {
	const saved = split?.detail ?? null;
	const people: string[] = saved?.people ?? (split?.people ?? []).map((p: any) => p.person);
	const byLine: Record<number, any> = {};
	for (const t of saved?.items ?? []) byLine[t.line] = t;
	const all = ['You', ...people];
	return {
		people: [...people],
		overrides: { ...(saved?.overrides ?? {}) },
		items: lines.map((l) => {
			const t = byLine[l.line];
			return t
				? { line: l.line, people: [...(t.people ?? [])], mode: (t.mode ?? 'even') as Mode, values: { ...(t.values ?? t.percents ?? {}) } }
				: { line: l.line, people: [...all], mode: 'even' as Mode, values: {} };
		})
	};
}

/** Someone joins: they are ticked on every line everyone shared until now. */
export function addPerson(d: Draft, name: string): Draft {
	name = name.trim();
	if (!name || name === 'You' || d.people.includes(name)) return d;
	const before = everyone(d);
	const all = (t: Tick) => before.every((n) => t.people.includes(n));
	return {
		...d,
		people: [...d.people, name],
		items: d.items.map((t) => (all(t) && t.mode === 'even' ? { ...t, people: [...t.people, name] } : t))
	};
}

export function removePerson(d: Draft, name: string): Draft {
	const drop = (o: Record<string, number>) => Object.fromEntries(Object.entries(o).filter(([k]) => k !== name));
	return {
		people: d.people.filter((n) => n !== name),
		overrides: drop(d.overrides),
		items: d.items.map((t) => ({ ...t, people: t.people.filter((n) => n !== name), values: drop(t.values) }))
	};
}

const tick = (d: Draft, line: number, f: (t: Tick) => Tick): Draft => ({ ...d, items: d.items.map((t) => (t.line === line ? f(t) : t)) });

/** Tick or untick one person on one line (keeps the line's mode; a new person starts at 0 / 1 share). */
export function toggle(d: Draft, line: number, name: string): Draft {
	return tick(d, line, (t) => {
		const on = t.people.includes(name);
		const values = { ...t.values };
		if (on) delete values[name];
		else if (t.mode === 'shares') values[name] = 1;
		else if (t.mode !== 'even') values[name] = 0;
		const order = everyone(d);
		const people = on ? t.people.filter((n) => n !== name) : order.filter((n) => n === name || t.people.includes(n));
		return { ...t, people, values };
	});
}

/** Every line: everyone (even), or all mine. */
export function setAll(d: Draft, who: 'everyone' | 'mine'): Draft {
	const people = who === 'everyone' ? everyone(d) : ['You'];
	return { ...d, items: d.items.map((t) => ({ ...t, people: [...people], mode: 'even', values: {} })) };
}

/** A new mode for a line, its fields starting from an even split of the line. */
export function setMode(d: Draft, line: number, amount: number, mode: Mode): Draft {
	return tick(d, line, (t) => {
		const n = t.people.length;
		const values: Record<string, number> = {};
		if (n && mode !== 'even') {
			const total = mode === 'percent' ? 100 : mode === 'amount' ? amount : n;
			let left = r2(total);
			t.people.forEach((p, i) => {
				const v = mode === 'shares' ? 1 : i === n - 1 ? r2(left) : r2(total / n);
				values[p] = v;
				left = r2(left - v);
			});
		}
		return { ...t, mode, values };
	});
}

export function setValue(d: Draft, line: number, name: string, v: number): Draft {
	return tick(d, line, (t) => ({ ...t, values: { ...t.values, [name]: Math.max(0, Number(v) || 0) } }));
}

/** A typed total for one person (null = back to what the lines give). */
export function setOverride(d: Draft, name: string, v: number | null): Draft {
	const overrides = { ...d.overrides };
	if (v === null || !Number.isFinite(v)) delete overrides[name];
	else overrides[name] = r2(Math.max(0, v));
	return { ...d, overrides };
}
export const resetOverrides = (d: Draft): Draft => ({ ...d, overrides: {} });

/**
 * A Cashew Bill Splitter summary into the draft. `me` = the Cashew name that is me ("" = none);
 * `names` maps a Cashew name to the person it is here (missing or "" = keep the Cashew name).
 */
export function applyImport(parsed: any, me: string, names: Record<string, string>, lines: Line[]): { draft: Draft; matched: number; unmatched: string[] } {
	const d: any = cashewSplitToDetail(parsed, lines, me);
	const to = (n: string) => (n === 'You' ? 'You' : names[n] || n);
	const re = (o: Record<string, number>) => {
		const out: Record<string, number> = {};
		for (const [k, v] of Object.entries(o)) out[to(k)] = r2((out[to(k)] || 0) + Number(v));
		return out;
	};
	return {
		draft: {
			people: [...new Set<string>(d.people.map(to))],
			overrides: re(d.overrides),
			items: d.items.map((t: any) => ({ line: t.line, people: [...new Set<string>(t.people.map(to))], mode: t.mode, values: re(t.values) }))
		},
		matched: d.matched,
		unmatched: d.unmatched
	};
}

/** What the split works out to (splitShares on this draft). */
export function work(d: Draft, lines: Line[], paid: number): any {
	return splitShares(lines.map((l) => ({ line: l.line, amount: l.amount })), d, Math.abs(paid));
}

/**
 * What Save sends: {people: [{person, amount}], detail} for `txn-split`, or {unsplit: true} when nobody
 * else pays anything. Null when it does not add up.
 */
export function savePayload(d: Draft, lines: Line[], paid: number): { unsplit: true } | { people: { person: string; amount: number }[]; detail: Draft } | null {
	const r = work(d, lines, paid);
	if (!r.ok) return null;
	const people = d.people.map((p) => ({ person: p, amount: r.shares[p] ?? 0 })).filter((p) => p.amount > 0);
	if (!people.length) return { unsplit: true };
	return { people, detail: d };
}
