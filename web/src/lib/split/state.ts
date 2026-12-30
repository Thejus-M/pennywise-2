// The bill splitter's working state, as pure functions (the page only renders it).
// Same shape the widget saves as txn.split.detail: {people, items: [{line, people, mode, values}], overrides}.
// "You" is me. Every function returns a new draft; nothing is changed in place.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { money } from '../format.ts';
import { cashewSplitToDetail, clubItems, clubOf, splitBreakdown, splitShares } from './maths.ts';

export type Mode = 'even' | 'percent' | 'amount' | 'shares';
export type Line = { line: number; description: string; amount: number; qty?: number | null; rate?: number | null };
/** Bill lines split as one (half + quarter mandi shared by three); its tick has line = id. */
export type Club = { id: string; name: string; lines: number[] };
/** What the splitter shows: a bill line, or a club of lines as one row. */
export type Row = { line: number | string; description: string; amount: number; qty?: number | null; rate?: number | null; members?: number[]; parts?: string[] };
export type Tick = { line: number | string; people: string[]; mode: Mode; values: Record<string, number> };
export type Extras = { mode: 'equal' | 'percent'; pct: Record<string, number> };
export type Draft = { people: string[]; items: Tick[]; overrides: Record<string, number>; clubs?: Club[]; extras?: Extras; whole?: Whole };
export type WholeMode = 'equal' | 'percent' | 'amount' | 'shares';
/** The whole payment split at once. `values`: only what was typed, by name ("You" is me). */
export type Whole = { mode: WholeMode; values: Record<string, number> };

const r2 = (n: number) => Math.round(n * 100) / 100;
const everyone = (d: Draft) => ['You', ...d.people];

/** The bill's lines: the linked receipt's items, else one "Whole bill" line for the paid amount. */
export function billLines(receipt: any, paid: number): Line[] {
	const items = (receipt?.items ?? []).filter((i: any) => Number(i.amount) > 0);
	if (items.length)
		return items.map((i: any) => ({ line: i.line, description: i.description || 'Item', amount: Number(i.amount), qty: i.qty, rate: i.rate }));
	return [{ line: 1, description: 'Whole bill', amount: Math.abs(paid) }];
}

/** The rows: the bill's lines, each club as one line (at its first line's place). */
export function rows(d: { clubs?: Club[] }, lines: Line[]): Row[] {
	const byLine = Object.fromEntries(lines.map((l) => [l.line, l]));
	return clubItems(lines, d).map((it: any) => {
		if (!it.club) return it as Row;
		const parts = it.members.map((m: number) => byLine[m]?.description ?? '');
		return { line: it.line, amount: it.amount, members: it.members, parts, description: it.club.name || parts.join(' + ') };
	});
}

/** Club two or more lines: the club is ticked for everyone who had any of them, split evenly. */
export function club(d: Draft, lines: Line[], picked: number[], name = ''): Draft {
	const clubs = d.clubs ?? [];
	const inClub = new Set(clubs.flatMap((c) => c.lines));
	const pick = lines.map((l) => l.line).filter((l) => picked.includes(l) && !inClub.has(l));
	if (pick.length < 2) return d;
	let n = 1;
	while (clubs.some((c) => c.id === 'c' + n)) n++;
	const id = 'c' + n;
	const had = new Set(d.items.filter((t) => pick.includes(t.line as number)).flatMap((t) => t.people));
	const next: Draft = { ...setWhole(d, null), clubs: [...clubs, { id, name: name.trim(), lines: pick }] };
	const tk: Tick = { line: id, people: everyone(d).filter((p) => had.has(p)), mode: 'even', values: {} };
	return { ...next, items: rows(next, lines).map((r) => (r.line === id ? tk : d.items.find((t) => t.line === r.line) ?? { line: r.line, people: everyone(d), mode: 'even' as Mode, values: {} })) };
}

/** A club back to its lines, each split evenly among the club's people. */
export function unclub(d: Draft, lines: Line[], id: string): Draft {
	const c = (d.clubs ?? []).find((x) => x.id === id);
	if (!c) return d;
	const who = d.items.find((t) => t.line === id)?.people ?? [];
	const next: Draft = { ...setWhole(d, null), clubs: (d.clubs ?? []).filter((x) => x.id !== id) };
	return {
		...next,
		items: rows(next, lines).map(
			(r) => (c.lines.includes(r.line as number) ? { line: r.line, people: [...who], mode: 'even' as Mode, values: {} } : d.items.find((t) => t.line === r.line) ?? { line: r.line, people: everyone(d), mode: 'even' as Mode, values: {} })
		)
	};
}

/**
 * What a split of the whole payment gives each one. Who has nothing typed shares the rest equally (one
 * share each by shares). `values`: what each field stands for; `left`: not given yet, or too much (below 0).
 * The same rules as `Whole::parts` in `crates/store/src/split.rs`.
 */
export function wholeParts(w: Whole, people: string[], paid: number): { amounts: Record<string, number>; values: Record<string, number>; left: number; problem: string } {
	const names = ['You', ...people];
	const n = names.length;
	paid = Math.abs(paid);
	const free = names.filter((p) => w.values[p] === undefined);
	const sum = names.reduce((a, p) => a + (w.values[p] ?? 0), 0);
	const fill = (each: number) => Object.fromEntries(names.map((p) => [p, w.values[p] ?? each]));
	if (w.mode === 'equal') return { amounts: apportion(paid, Object.fromEntries(names.map((p) => [p, 1]))), values: {}, left: 0, problem: '' };
	if (w.mode === 'shares') {
		const values = fill(1);
		const none = names.every((p) => !values[p]);
		return { amounts: none ? Object.fromEntries(names.map((p) => [p, 0])) : apportion(paid, values), values, left: 0, problem: none ? 'Nobody has a share' : '' };
	}
	if (w.mode === 'percent') {
		const gap = 100 - sum;
		const near = 0.05 * n + 1e-6;
		// 33 for each of three means the same for everyone.
		const even = !free.length && names.every((p) => w.values[p] === Math.round(100 / n));
		const off = !even && (gap < -near || (!free.length && gap > near));
		const values = fill(free.length ? Math.max(0, gap) / free.length : 0);
		const amounts = off ? Object.fromEntries(names.map((p) => [p, r2((paid * values[p]) / 100)])) : apportion(paid, values);
		return { amounts, values, left: off ? r2(gap) : 0, problem: off ? (gap > 0 ? `${r2(gap)}% left to give` : `${r2(-gap)}% too much`) : '' };
	}
	const rest = r2(paid - names.reduce((a, p) => a + r2(w.values[p] ?? 0), 0));
	const part = rest > 0 && free.length ? apportion(rest, Object.fromEntries(free.map((p) => [p, 1]))) : {};
	const amounts = Object.fromEntries(names.map((p) => [p, r2(w.values[p] ?? part[p] ?? 0)]));
	const off = rest < 0 || (!free.length && rest > 0);
	return { amounts, values: amounts, left: off ? rest : 0, problem: off ? (rest > 0 ? `${money(rest)} left to give` : `${money(-rest)} too much`) : '' };
}

/** The draft with the whole-payment split worked out as fixed totals, for the sums and for saving. */
export function resolved(d: Draft, paid: number): Draft {
	if (!d.whole || !d.people.length) return d;
	const { amounts } = wholeParts(d.whole, d.people, paid);
	return { ...d, overrides: Object.fromEntries(d.people.map((n) => [n, amounts[n]])) };
}

/** Split the whole payment at once; null: by item again. The picks by item stay as they are. */
export function setWhole(d: Draft, whole: Whole | null): Draft {
	const { whole: _was, ...rest } = d;
	return whole ? { ...rest, overrides: {}, whole } : rest;
}

/** One person's part, line by line, with their equal part of tax, discount and round off. */
export function breakdown(d: Draft, lines: Line[], paid: number, name: string, extraLines: { label: string; amount: number }[] = []): any {
	return splitBreakdown(lines.map((l) => ({ line: l.line, amount: l.amount })), resolved(d, paid), Math.abs(paid), name, extraLines);
}

/**
 * Who had which item of a split payment, for the screens. The saved detail when it names everyone who
 * has a part. Else (split on the bill board, or a person renamed since) it is worked out from the
 * bill's picks, with the saved amounts as fixed totals when the equal tax share gives other amounts;
 * `derived` marks it. Null when there is nothing to show by item.
 */
export function itemDetail(saved: any, people: { person: string; share: number }[], assign: Record<string, any> | null, lines: Line[], paid: number): any {
	const low = (s: string) => s.toLowerCase();
	if (Array.isArray(saved?.items) && saved.items.length) {
		const named = new Set((saved.people ?? []).map(low));
		if (people.every((p) => named.has(low(p.person)))) return saved;
	}
	const names = people.map((p) => p.person);
	const onBill = new Set(Object.values(assign ?? {}).flatMap((a: any) => a.people ?? []).map(low));
	if (!names.every((n) => onBill.has(low(n)))) return null;
	const items = lines.map((l) => {
		const a = assign?.[l.line];
		const who = a ? [...(a.me === false ? [] : ['You']), ...names.filter((n) => (a.people ?? []).some((x: string) => low(x) === low(n)))] : ['You'];
		return { line: l.line, people: who, mode: (a?.mode ?? 'even') as Mode, values: { ...a?.values } };
	});
	return { people: names, items, overrides: fixedTotals({ people: names, items, overrides: {} }, people, lines, paid), clubs: [], derived: true };
}

/** The saved amounts as typed totals, only when the items alone give other amounts. */
function fixedTotals(d: Draft, people: { person: string; share: number }[], lines: Line[], paid: number): Record<string, number> {
	const r = work(d, lines, paid);
	return people.every((p) => Math.abs((r.shares[p.person] ?? 0) - p.share) < 0.015) ? {} : Object.fromEntries(people.map((p) => [p.person, p.share]));
}

/** Who had a bill line (a club gives its people to each of its lines); null when the detail does not say. */
export function whoHad(detail: any, line: number): string[] | null {
	const key = clubOf(detail, line)?.id ?? line;
	const t = (detail?.items ?? []).find((x: any) => x.line === key);
	return t ? [...(t.people ?? [])] : null;
}

/** The draft for a payment: its saved split, with a tick row for every line (a new line: everyone). Not split
 *  yet: nobody is on an item before the user says so. One line for the whole bill is everybody's. */
export function load(split: any, lines: Line[]): Draft {
	const saved = split?.detail ?? null;
	const people: string[] = saved?.people ?? (split?.people ?? []).map((p: any) => p.person);
	const byLine: Record<string, any> = {};
	for (const t of saved?.items ?? []) byLine[t.line] = t;
	const all = ['You', ...people];
	const clubs: Club[] = (saved?.clubs ?? []).map((c: any) => ({ id: c.id, name: c.name ?? '', lines: [...c.lines] }));
	const draft: Draft = {
		people: [...people],
		overrides: { ...(saved?.overrides ?? {}) },
		clubs,
		...(saved?.extras ? { extras: { mode: saved.extras.mode === 'percent' ? 'percent' : 'equal', pct: { ...(saved.extras.pct ?? {}) } } as Extras } : {}),
		items: rows({ clubs }, lines).map((l) => {
			const t = byLine[l.line];
			return t
				? { line: l.line, people: t.people?.length ? [...t.people] : ['You'], mode: (t.mode ?? 'even') as Mode, values: { ...(t.values ?? t.percents ?? {}) } }
				: { line: l.line, people: split || lines.length === 1 ? [...all] : [], mode: 'even' as Mode, values: {} };
		})
	};
	if (saved?.whole) return setWhole(draft, { mode: saved.whole.mode, values: { ...saved.whole.values } });
	// One line that is all of the payment: its own split is the split of the payment.
	const one = draft.items[0];
	if (lines.length === 1 && people.length && one.mode !== 'even' && !Object.keys(draft.overrides).length && Math.abs(lines[0].amount - Math.abs(Number(split?.paid) || 0)) < 0.01)
	{
		const whole: Whole = { mode: one.mode, values: Object.fromEntries(all.map((n) => [n, one.people.includes(n) ? Number(one.values[n]) || 0 : 0])) };
		// Only when it says the same: an older split that is a little off opens as it was saved.
		const now = wholeParts(whole, people, Number(split?.paid) || 0);
		const was = work(draft, lines, Number(split?.paid) || 0);
		if (!now.problem && people.every((n) => Math.abs(now.amounts[n] - (was.shares[n] ?? 0)) < 0.005)) return setWhole({ ...draft, items: [{ ...one, people: all, mode: 'even', values: {} }] }, whole);
	}
	// Split by amount only: start from the amounts that are saved.
	if (!saved && split?.people?.length) draft.overrides = fixedTotals(draft, split.people, lines, split.paid);
	if (lines.length === 1 && Object.keys(draft.overrides).length && Math.abs(lines[0].amount - Math.abs(Number(split?.paid) || 0)) < 0.01) return setWhole(draft, { mode: 'amount', values: draft.overrides });
	return draft;
}

/** Someone joins the split. They are on no item yet: the user picks the item, then who had it. */
export function addPerson(d: Draft, name: string): Draft {
	name = name.trim();
	if (!name || name === 'You' || d.people.includes(name)) return d;
	return {
		...d,
		people: [...d.people, name],
		items: d.items.length === 1 && d.items[0].mode === 'even' ? [{ ...d.items[0], people: [...d.items[0].people, name] }] : d.items
	};
}

export function removePerson(d: Draft, name: string): Draft {
	const drop = (o: Record<string, number>) => Object.fromEntries(Object.entries(o).filter(([k]) => k !== name));
	return {
		...d,
		people: d.people.filter((n) => n !== name),
		overrides: drop(d.overrides),
		...(d.whole ? { whole: { ...d.whole, values: drop(d.whole.values) } } : {}),
		items: d.items.map((t) => ({ ...t, people: t.people.filter((n) => n !== name), values: drop(t.values) }))
	};
}

/** A change of one line: the bill is split by item from now on. */
const tick = (d: Draft, line: number | string, f: (t: Tick) => Tick): Draft => ({ ...setWhole(d, null), items: d.items.map((t) => (t.line === line ? f(t) : t)) });

/** Tick or untick one person on one line (keeps the line's mode; a new person starts at 0 / 1 share). */
export function toggle(d: Draft, line: number | string, name: string): Draft {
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

/** A person picked for one line: in the split too, and out of it again with their last line. */
export function pick(d: Draft, line: number | string, name: string): Draft {
	const had = d.items.find((t) => t.line === line)?.people.includes(name);
	const next = toggle(name === 'You' || d.people.includes(name) ? d : { ...d, people: [...d.people, name] }, line, name);
	const gone = had && name !== 'You' && next.overrides[name] === undefined && !next.items.some((t) => t.people.includes(name));
	return gone ? removePerson(next, name) : next;
}

/** The lines that nobody has yet. */
export const openRows = (d: Draft, lines: Line[]): Row[] =>
	d.whole || !d.people.length ? [] : rows(d, lines).filter((r) => !d.items.find((t) => t.line === r.line)?.people.length);
/** All of them are mine. */
export const restMine = (d: Draft): Draft => ({ ...d, items: d.items.map((t) => (t.people.length ? t : { ...t, people: ['You'], mode: 'even', values: {} })) });
/** My part so far: a line that nobody has yet, and its tax, is not mine. */
export function minePart(d: Draft, lines: Line[], res: any): number {
	const mine = res?.mine ?? 0;
	const has = (r: Row) => d.items.find((t) => t.line === r.line)?.people ?? [];
	const all = d.whole || lines.length < 2 ? [] : rows(d, lines);
	const open = all.filter((r) => !has(r).length).reduce((a, r) => a + r.amount, 0);
	if (!open || d.overrides?.You !== undefined) return mine;
	if (!all.some((r) => has(r).includes('You'))) return 0;
	const sum = all.reduce((a, r) => a + Math.max(0, r.amount), 0);
	return r2(Math.max(0, mine - open - (d.extras?.mode === 'percent' && sum ? ((res?.extras ?? 0) * open) / sum : 0)));
}

/** Every line: everyone (even), or all mine. */
export function setAll(d: Draft, who: 'everyone' | 'mine'): Draft {
	const people = who === 'everyone' ? everyone(d) : ['You'];
	return { ...setWhole(d, null), items: d.items.map((t) => ({ ...t, people: [...people], mode: 'even', values: {} })) };
}

/** A new mode for a line, its fields starting from an even split of the line. */
export function setMode(d: Draft, line: number | string, amount: number, mode: Mode): Draft {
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

export function setValue(d: Draft, line: number | string, name: string, v: number): Draft {
	return tick(d, line, (t) => ({ ...t, values: { ...t.values, [name]: Math.max(0, Number(v) || 0) } }));
}

/** A typed total for one person (null = back to what the lines give). */
export function setOverride(d: Draft, name: string, v: number | null): Draft {
	if (d.whole) {
		const values = d.whole.mode === 'amount' ? { ...d.whole.values } : {};
		if (v === null || !Number.isFinite(v)) delete values[name];
		else values[name] = r2(Math.max(0, v));
		return { ...d, whole: { mode: 'amount', values } };
	}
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
	return splitShares(lines.map((l) => ({ line: l.line, amount: l.amount })), resolved(d, paid), Math.abs(paid));
}

export type Problem = { text: string; /** The line to open. */ line?: number | string; /** The person whose total to open. */ person?: string; /** Items that nobody has yet. */ open?: boolean };
export type SplitState = { ok: boolean; res: any; problem: Problem | null; /** What is wrong with a line, by line. */ lines: Record<string, string>; /** What is left of a line to give, in its own unit (₹ or %). */ left: Record<string, number> };

/** 33% for each of three: whole numbers that mean "the same for everyone". */
const evenPercents = (t: Tick): boolean => {
	const each = Math.round(100 / t.people.length);
	return t.people.length > 2 && t.people.every((n) => Number(t.values[n]) === each);
};

/** Does the split add up, and if not, where is it wrong? The page, the pop-up, Save and Share all ask here. */
export function splitState(d: Draft, lines: Line[], paid: number): SplitState {
	const res = work(d, lines, paid);
	const bad: Record<string, string> = {};
	const left: Record<string, number> = {};
	let first: Problem | null = null;
	for (const r of rows(d, lines)) {
		const t = d.items.find((x) => x.line === r.line);
		if (!t || !t.people.length) continue;
		const sum = t.people.reduce((a, n) => a + Math.max(0, Number(t.values[n]) || 0), 0);
		const gap = res.lineErrors[r.line];
		if (t.mode === 'amount' && gap) {
			left[r.line] = gap;
			bad[r.line] = gap > 0 ? `${money(gap)} not given to anyone` : `${money(-gap)} too much`;
		} else if (t.mode === 'percent' && t.people.length > 1 && Math.abs(100 - sum) > 0.05 * t.people.length + 1e-6 && !evenPercents(t)) {
			// 3 × 33.3 is rounding, 90 is not.
			left[r.line] = r2(100 - sum);
			bad[r.line] = sum < 100 ? `${left[r.line]}% still to give` : `${-left[r.line]}% too much`;
		} else if (t.mode === 'shares' && sum <= 0) bad[r.line] = 'Nobody has a share';
		if (bad[r.line]) first ??= { text: `${r.description}: ${bad[r.line]}`, line: r.line };
	}
	if (d.whole && d.people.length) {
		const w = wholeParts(d.whole, d.people, paid);
		return { ok: !w.problem, res, problem: w.problem ? { text: w.problem } : null, lines: {}, left: {} };
	}
	const open = openRows(d, lines);
	if (open.length) first ??= { text: open.length === 1 ? `${open[0].description}: who had it?` : `${open.length} items: who had them?`, line: open[0].line, open: true };
	// Every other person has a typed total: the lines only explain it, and change no amount.
	if (res.allFixed) first = null;
	const typed = d.people.filter((n) => d.overrides[n] !== undefined);
	const over = r2(typed.reduce((a, n) => a + d.overrides[n], 0) - Math.abs(paid));
	if (over > 0) first = { text: `Typed totals are ${money(over)} more than the ${money(Math.abs(paid))} paid`, person: [...typed].sort((a, b) => d.overrides[b] - d.overrides[a])[0] };
	else if (!res.ok) first ??= { text: `More than the ${money(Math.abs(paid))} paid` };
	return { ok: !first, res, problem: first, lines: bad, left };
}

/** " × 4", or nothing when the name says it already ("Garlic naan x4") or it is a weight. */
export function qtyText(l: Row): string {
	const q = Number(l.qty);
	if (!q || q === 1 || !Number.isInteger(q)) return '';
	return new RegExp(`(^|[^0-9.])${q}(?![0-9.])`).test(l.description) ? '' : ` × ${q}`;
}

/**
 * What Save sends: {people: [{person, amount}], detail} for `txn-split`, or {unsplit: true} when nobody
 * else pays anything. Null when it does not add up.
 */
export function savePayload(d: Draft, lines: Line[], paid: number): { unsplit: true } | { people: { person: string; amount: number }[]; detail: Draft } | null {
	const { ok, res: r } = splitState(d, lines, paid);
	if (!ok) return null;
	const people = d.people.map((p) => ({ person: p, amount: r.shares[p] ?? 0 })).filter((p) => p.amount > 0);
	if (!people.length) return { unsplit: true };
	return { people, detail: resolved(d, paid) };
}

/** What a person's total is of the payment, as a percentage with one decimal. */
export function personPct(total: number, paid: number): number {
	return paid > 0 ? Math.round((total / paid) * 1000) / 10 : 0;
}

/** Is "You" on at least one line? A split without me has no line with You. */
export const includesMe = (d: Draft): boolean => (d.whole ? d.whole.values.You !== 0 : d.items.some((t) => t.people.includes('You')) || d.items.every((t) => !t.people.length)) || d.overrides?.You !== undefined;

/** Include me or not, on every line. Off: You leave every line; a line only You had goes to all the others
 *  (a line nobody ticked would be mine). Needs at least one other person; else nothing changes. */
export function setIncludeMe(d: Draft, on: boolean): Draft {
	if (d.whole && d.people.length) {
		const { You: _me, ...values } = d.whole.values;
		return { ...d, whole: { mode: d.whole.mode === 'equal' && !on ? 'shares' : d.whole.mode, values: on ? values : { ...values, You: 0 } } };
	}
	if (on) {
		return {
			...d,
			items: d.items.map((t) => {
				if (t.people.includes('You') || !t.people.length) return t; // nobody yet stays nobody
				const values = { ...t.values };
				if (t.mode === 'shares') values.You = 1;
				else if (t.mode !== 'even') values.You = 0;
				return { ...t, people: ['You', ...t.people], values };
			})
		};
	}
	if (d.people.length === 0) return d;
	return {
		...d,
		overrides: Object.fromEntries(Object.entries(d.overrides).filter(([n]) => n !== 'You')),
		items: d.items.map((t) => {
			if (!t.people.length) return t;
			const rest = t.people.filter((n) => n !== 'You');
			if (rest.length === 0) return { ...t, people: [...d.people], mode: 'even' as Mode, values: {} };
			const values = { ...t.values };
			delete values.You;
			return { ...t, people: rest, values };
		})
	};
}

/** Split `total` by `weights` to the paisa (largest remainder), so the parts add up to `total`.
 *  A zero weight gets nothing. All weights 0: every name gets an even part. */
export function apportion(total: number, weights: Record<string, number>): Record<string, number> {
	const names = Object.keys(weights);
	const out: Record<string, number> = Object.fromEntries(names.map((n) => [n, 0]));
	if (!names.length) return out;
	const cents = Math.round(total * 100);
	const sum = names.reduce((a, n) => a + Math.max(0, weights[n]), 0);
	const w = sum > 0 ? (n: string) => Math.max(0, weights[n]) / sum : () => 1 / names.length;
	const raw = names.map((n) => ({ n, v: cents * w(n) }));
	let left = cents - raw.reduce((a, r) => a + Math.floor(r.v), 0);
	const parts = Object.fromEntries(raw.map((r) => [r.n, Math.floor(r.v)]));
	[...raw].sort((a, b) => b.v - Math.floor(b.v) - (a.v - Math.floor(a.v))).forEach((r) => {
		if (left > 0 && w(r.n) > 0) { parts[r.n]++; left--; }
	});
	for (const n of names) out[n] = parts[n] / 100;
	return out;
}

/** Tax and extras: Equal (default), or Percentage: each person pays the same share of the extras as their share of the items. */
export function setExtras(d: Draft, mode: 'equal' | 'percent'): Draft {
	if (mode === 'equal') {
		const { extras: _drop, ...rest } = d;
		return rest as Draft;
	}
	return { ...d, extras: { mode, pct: {} } };
}

/** The extras shares now, per person (You included), in percent of the extras. */
export function extrasPercents(d: Draft, lines: Line[], paid: number): Record<string, number> {
	const r = work(d, lines, paid);
	const out: Record<string, number> = {};
	for (const n of ['You', ...d.people]) out[n] = r.extras ? Math.round(((r.extraOf?.[n] ?? 0) / r.extras) * 1000) / 10 : 0;
	return out;
}
