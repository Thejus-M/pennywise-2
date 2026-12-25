// Figures for the Home dashboard. Pure functions over snapshot rows.
// Money between your own accounts is neither spending nor income. A refund
// is neither either: it is left out, and the purchase it refunds counts only
// for the part that was not given back (in the purchase's own month).

import { inPicks, type Pick } from '#lib/categories.ts';

/* eslint-disable @typescript-eslint/no-explicit-any */
type Txn = any;

const isTransfer = (t: Txn) => !!(t.transferId || t.transferSelf);
const isRefund = (t: Txn) => t.refundOf !== undefined;
/** A friend paying back their share of a group payment (txdb splits): not income. */
const isRepay = (t: Txn) => (t as any).repays !== undefined;

// Refunds are neither income nor spending (owner's rule, 2026-11-22): a
// refund row counts for nothing, and the purchase it refunds counts only
// for the part that was not given back. The map is built once per rows array.
const refundCache = new WeakMap<Txn[], Map<string, number>>();
export function refundedMap(rows: Txn[]): Map<string, number> {
	let m = refundCache.get(rows);
	if (m) return m;
	m = new Map();
	for (const t of rows) if (isRefund(t) && t.refundOf && t.amount > 0) m.set(t.refundOf, (m.get(t.refundOf) ?? 0) + t.amount);
	refundCache.set(rows, m);
	return m;
}
/** A trip's row (txdb trips): left out of everyday spending, counted as its trip instead. */
const isTrip = (t: Txn) => t.tripId !== undefined && t.tripId !== null;
/** What a row counts as everyday spending: the debit less what was refunded on it; 0 for a trip's row
 *  (the trip shows as one figure of its own, tripsInPeriod). */
function spendOf(t: Txn, refunded: Map<string, number>): number {
	if (isTrip(t)) return t.tripRest?.amount ?? 0; // lines that stay out of the trip (groceries on its bill)
	return costOf(t, refunded);
}
/** What a row cost me (trip or not): the debit, my share of a group payment, less what was refunded. */
function tripCostOf(t: Txn, refunded: Map<string, number>): number {
	return t.tripPart ?? costOf(t, refunded);
}
export function costOf(t: Txn, refunded: Map<string, number>): number {
	if (isTransfer(t) || isRefund(t) || !(t.amount < 0)) return 0;
	// A payment made for a group: only my share is my spend.
	const split = (t as any).split as { myShare: number } | undefined;
	const paid = split ? split.myShare : -t.amount;
	return Math.max(0, paid - (refunded.get(t.id) ?? 0));
}
/** The bank charge on the out side of a transfer (TR15): the only part of a
 *  transfer that counts as spending, under the bank-fees category. */
const feeOf = (t: Txn): number => (isTransfer(t) && t.amount < 0 && t.transferFee > 0 ? t.transferFee : 0);
import { dayWords, monthOf } from './format.ts';
export const FEE_CATEGORY = 'Bank & Card Fees';

export function daysInMonth(ym: string): number {
	const [y, m] = ym.split('-').map(Number);
	return new Date(y, m, 0).getDate();
}

export function shiftYm(ym: string, delta: number): string {
	const [y, m] = ym.split('-').map(Number);
	const i = y * 12 + (m - 1) + delta;
	return `${Math.floor(i / 12)}-${String((i % 12) + 1).padStart(2, '0')}`;
}

// ---- periods: a month "YYYY-MM" or an Indian financial year "FY-YYYY"
// (April YYYY to March YYYY+1) -------------------------------------------

export const isFy = (p: string) => p.startsWith('FY-');
// a custom period "R:<from>:<to>" (ISO days, inclusive)
export const isRange = (p: string) => p.startsWith('R:');
export const isMonth = (p: string) => /^\d{4}-\d{2}$/.test(p);
export const rangeOf = (from: string, to: string) => `R:${from}:${to}`;
const addDays = (iso: string, n: number) => {
	const [y, m, d] = iso.split('-').map(Number);
	const t = new Date(Date.UTC(y, m - 1, d + n));
	return t.toISOString().slice(0, 10);
};
const daysBetween = (a: string, b: string) => Math.round((Date.parse(b) - Date.parse(a)) / 86_400_000);

/** The financial year a date falls in: 2026-03-31 is FY-2025, 2026-04-01 is FY-2026. */
export function fyOf(dateIso: string): string {
	const y = Number(dateIso.slice(0, 4));
	return `FY-${Number(dateIso.slice(5, 7)) >= 4 ? y : y - 1}`;
}

/** The quick periods above the calendar: the name, the first day, the last day. */
export function quickPeriods(today: string): [string, string, string][] {
	const back = (n: number) => new Date(Date.parse(today + 'T00:00:00Z') - n * 864e5).toISOString().slice(0, 10);
	const [a, b] = periodRange(`FY-${Number(fyOf(today).slice(3)) - 1}`);
	return [['Last 30 days', back(29), today], ['Last 90 days', back(89), today], ['Last FY', a, b]];
}

/** "FY 26-27". */
export function fyLabel(p: string): string {
	const y = Number(p.slice(3));
	return `FY ${String(y % 100).padStart(2, '0')}-${String((y + 1) % 100).padStart(2, '0')}`;
}

/** First and last day of a period, inclusive. */
export function periodRange(p: string): [string, string] {
	if (isFy(p)) {
		const y = Number(p.slice(3));
		return [`${y}-04-01`, `${y + 1}-03-31`];
	}
	if (isRange(p)) return [p.slice(2, 12), p.slice(13, 23)];
	return [`${p}-01`, `${p}-${String(daysInMonth(p)).padStart(2, '0')}`];
}

export function inPeriod(dateIso: string | undefined, p: string): boolean {
	if (!dateIso) return false;
	if (isMonth(p)) return dateIso.slice(0, 7) === p;
	const [a, b] = periodRange(p);
	const d = dateIso.slice(0, 10);
	return d >= a && d <= b;
}

export function shiftPeriod(p: string, delta: number): string {
	if (isRange(p)) {
		// the same number of days, just before (or after)
		const [a, b] = periodRange(p);
		const n = (daysBetween(a, b) + 1) * delta;
		return rangeOf(addDays(a, n), addDays(b, n));
	}
	return isFy(p) ? `FY-${Number(p.slice(3)) + delta}` : shiftYm(p, delta);
}

/** The months of a period, oldest first. */
export function periodMonths(p: string): string[] {
	if (isMonth(p)) return [p];
	if (isRange(p)) {
		const [a, b] = periodRange(p);
		const out: string[] = [];
		for (let m = a.slice(0, 7); m <= b.slice(0, 7); m = shiftYm(m, 1)) out.push(m);
		return out;
	}
	const y = Number(p.slice(3));
	return Array.from({ length: 12 }, (_, i) => shiftYm(`${y}-04`, i));
}

export function periodName(p: string): string {
	if (isRange(p)) {
		const [a, b] = periodRange(p);
		const f = (d: string, y: boolean) => dayWords(d, y);
		const year = a.slice(0, 4) !== b.slice(0, 4);
		return a === b ? f(a, true) : `${f(a, year)} – ${f(b, true)}`;
	}
	return isFy(p) ? fyLabel(p) : monthName(p);
}

export function monthName(ym: string, long = true): string {
	return `${monthOf(ym, !long)} ${ym.slice(0, 4)}`;
}

/** Spend for each day of the month (index 0 = day 1), refunds taken off
 *  the day they arrived. Days before 1 or after the month end are ignored. */
export function dailySpend(rows: Txn[], ym: string): number[] {
	const out = new Array(daysInMonth(ym)).fill(0);
	const refunded = refundedMap(rows);
	for (const t of rows) {
		if (!t.date || t.date.slice(0, 7) !== ym) continue;
		const d = Number(t.date.slice(8, 10)) - 1;
		if (d < 0 || d >= out.length) continue;
		out[d] += isTransfer(t) ? feeOf(t) : spendOf(t, refunded);
	}
	return out.map((v) => Math.round(v * 100) / 100);
}

/** Running total of daily spend, never below zero. */
export function cumulative(days: number[]): number[] {
	let run = 0;
	return days.map((v) => (run = Math.max(0, run + v)));
}

export type CategorySlice = { name: string; amount: number; share: number; count: number };

/** Spend by category in a period (a month or an FY), largest first. Uncategorised rows go
 *  under "Uncategorized". A refunded purchase counts only its unrefunded part. */
export function categorySpend(rows: Txn[], ym: string): CategorySlice[] {
	const by = new Map<string, { amount: number; count: number }>();
	const refunded = refundedMap(rows);
	for (const t of rows) {
		if (!inPeriod(t.date, ym)) continue;
		const v = isTransfer(t) ? feeOf(t) : spendOf(t, refunded);
		if (!v) continue;
		// A bill whose items are in several categories: the spend splits by those parts
		// (they add up to the paid amount, so scale them to the unrefunded part `v`).
		const parts: { category: string; amount: number }[] | undefined = isTransfer(t) ? undefined : isTrip(t) ? t.tripRest?.parts : (t as any).categoryParts;
		const paid = parts?.reduce((s, p) => s + p.amount, 0) ?? 0;
		const slices: [string, number][] = parts?.length && paid > 0
			? parts.map((p) => [p.category || 'Uncategorized', (v * p.amount) / paid])
			: [[isTransfer(t) ? FEE_CATEGORY : (isTrip(t) ? '' : t.category) || 'Uncategorized', v]];
		for (const [name, amount] of slices) {
			const cur = by.get(name) ?? { amount: 0, count: 0 };
			cur.amount += amount;
			cur.count += 1;
			by.set(name, cur);
		}
	}
	const list = [...by.entries()]
		.map(([name, x]) => ({ name, amount: Math.round(x.amount * 100) / 100, count: x.count, share: 0 }))
		.filter((x) => x.amount > 0.004);
	const total = list.reduce((s, x) => s + x.amount, 0);
	for (const x of list) x.share = total > 0 ? x.amount / total : 0;
	return list.sort((a, b) => b.amount - a.amount);
}

/** Spend up to the same day of the previous month, for "vs last month". */
export function spentToDay(rows: Txn[], ym: string, day: number): number {
	const days = dailySpend(rows, ym);
	return Math.max(0, days.slice(0, Math.min(day, days.length)).reduce((s, v) => s + v, 0));
}

/** Hours since an ISO time, or null. */
export function hoursSince(iso: string | undefined, now = Date.now()): number | null {
	if (!iso) return null;
	const t = new Date(iso).getTime();
	return Number.isFinite(t) ? Math.max(0, (now - t) / 3_600_000) : null;
}

/** "just now", "3h ago", "2d ago". */
export function ago(iso: string | undefined, now = Date.now()): string {
	const h = hoursSince(iso, now);
	if (h === null) return 'never';
	if (h < 1) return 'just now';
	if (h < 24) return `${Math.floor(h)}h ago`;
	return `${Math.floor(h / 24)}d ago`;
}

/** How old the figures are: the oldest fetch of the banks that are set up. `old`: older than the user's limit. */
export function dataAge(banks: { label: string; at?: string }[], now = Date.now(), staleHours = 48): { text: string; old: boolean } | null {
	const known = banks.filter((b) => hoursSince(b.at, now) !== null).sort((a, b) => a.at!.localeCompare(b.at!));
	if (!known.length) return null;
	const first = known[0];
	const old = hoursSince(first.at, now)! >= staleHours;
	return { text: old && known.length > 1 ? `${first.label} fetched ${ago(first.at, now)}` : `Fetched ${ago(first.at, now)}`, old };
}

/** One colour for how much of the credit is used, on every screen. */
export const creditTone = (percent: number): string => (percent >= 50 ? 'var(--debit)' : percent >= 30 ? 'var(--pending)' : 'var(--accent)');

export type Freshness = 'fresh' | 'stale' | 'failed' | 'mismatch' | 'never';

/** fresh: fetched within `staleHours`; stale: older; failed: the last run
 *  ended in error; mismatch: the running balances do not add up. */
export function freshness(
	lastIso: string | undefined,
	stage: string | undefined,
	now = Date.now(),
	staleHours = 48,
	mismatch = false
): Freshness {
	if (stage === 'error') return 'failed';
	if (mismatch) return 'mismatch';
	const h = hoursSince(lastIso, now);
	if (h === null) return 'never';
	return h < staleHours ? 'fresh' : 'stale';
}

export const freshnessText: Record<Freshness, string> = {
	fresh: 'Up to date',
	stale: 'Not fetched lately',
	failed: 'Last fetch failed',
	mismatch: 'Balance check failed',
	never: 'Never fetched'
};

const median = (list: number[]): number => {
	const s = [...list].sort((a, b) => a - b);
	const mid = Math.floor(s.length / 2);
	return !s.length ? 0 : s.length % 2 ? s[mid] : (s[mid - 1] + s[mid]) / 2;
};

/** The period `k` before `p`, cut at the same day as today when `p` still runs: a part of a month is
 *  compared with the same part of the months before, never with whole ones. */
export function sameSpan(p: string, k: number, today: string): string {
	const [from, to] = periodRange(p);
	const [a, b] = periodRange(shiftPeriod(p, -k));
	if (today < from || today >= to) return rangeOf(a, b);
	if (isRange(p)) return rangeOf(a, addDays(a, daysBetween(from, today)));
	const m = shiftYm(today.slice(0, 7), isFy(p) ? -12 * k : -k);
	return rangeOf(a, `${m}-${String(Math.min(Number(today.slice(8, 10)), daysInMonth(m))).padStart(2, '0')}`);
}

export type Usual = {
	/** Median for each category over the periods that have any spending. */
	by: Map<string, number>;
	/** How many earlier periods there are to compare with. */
	periods: number;
	/** Categories with a payment before this period, at any time. */
	seen: Set<string>;
};

/** What each category usually costs by this day of the period, from the `count` periods before. */
export function categoryUsual(rows: Txn[], p: string, today: string, count = 3): Usual {
	const spans: Map<string, number>[] = [];
	for (let k = 1; k <= count; k++) {
		// A period with no spending at all is one with no data.
		if (!categorySpend(rows, shiftPeriod(p, -k)).length) continue;
		spans.push(new Map(categorySpend(rows, sameSpan(p, k, today)).map((c) => [c.name, c.amount])));
	}
	const by = new Map<string, number>();
	for (const name of new Set(spans.flatMap((m) => [...m.keys()]))) by.set(name, Math.round(median(spans.map((m) => m.get(name) ?? 0)) * 100) / 100);
	const before = addDays(periodRange(p)[0], -1);
	const seen = new Set(categorySpend(rows, rangeOf('0000-01-01', before)).map((c) => c.name));
	return { by, periods: spans.length, seen };
}

/** How an amount stands to the usual one: within 10% or ₹100 it is as usual. */
export function against(amount: number, usual: number): 'same' | 'more' | 'less' {
	const d = amount - usual;
	return Math.abs(d) <= Math.max(100, usual * 0.1) ? 'same' : d > 0 ? 'more' : 'less';
}

/** The period in words, for a sentence: "this month", "in September 2025", "in FY 25-26", "in this period". */
export function periodWords(p: string, today: string): string {
	if (isRange(p)) return 'in this period';
	return inPeriod(today, p) ? (isFy(p) ? 'this year' : 'this month') : `in ${periodName(p)}`;
}

export type Payee = { key: string; name: string; amount: number; count: number; category: string };

/** This month's payees by money spent (transfers and refunds left out; a
 *  refunded purchase counts only its unrefunded part). */
export function topPayees(rows: Txn[], ym: string, nameOf: (t: Txn) => string, limit = 8): Payee[] {
	const by = new Map<string, Payee>();
	const refunded = refundedMap(rows);
	for (const t of rows) {
		if (!inPeriod(t.date, ym)) continue;
		const v = spendOf(t, refunded);
		if (!v) continue;
		const key = t.groupKey || t.merchant;
		const cur = by.get(key) ?? { key, name: nameOf(t), amount: 0, count: 0, category: t.category || '' };
		cur.amount += v;
		cur.count += 1;
		by.set(key, cur);
	}
	return [...by.values()]
		.filter((p) => p.amount > 0.004)
		.map((p) => ({ ...p, amount: Math.round(p.amount * 100) / 100 }))
		.sort((a, b) => b.amount - a.amount)
		.slice(0, limit);
}

/** Money in for each day of the month (index 0 = day 1): credits that are
 *  not transfers between your own accounts and not refunds. */
export function dailyIncome(rows: Txn[], ym: string): number[] {
	const out = new Array(daysInMonth(ym)).fill(0);
	for (const t of rows) {
		if (!t.date || t.date.slice(0, 7) !== ym || isTransfer(t) || isRefund(t) || isRepay(t) || t.amount <= 0) continue;
		const d = Number(t.date.slice(8, 10)) - 1;
		if (d >= 0 && d < out.length) out[d] += t.amount;
	}
	return out.map((v) => Math.round(v * 100) / 100);
}

export type HeatDay = { day: number; date: string; spend: number; income: number; level: number; due: boolean };

/** One cell per day of the month: spend, money in, a 0..4 level for colour
 *  (four equal groups of the days with spending, so one rent day does not hide the rest), and whether a card bill falls due
 *  that day. */
export function heatDays(rows: Txn[], ym: string, dueDates: string[] = []): HeatDay[] {
	const days = dailySpend(rows, ym);
	const income = dailyIncome(rows, ym);
	const spent = days.filter((v) => v > 0).sort((a, b) => a - b);
	const due = new Set(dueDates);
	return days.map((v, i) => {
		const date = `${ym}-${String(i + 1).padStart(2, '0')}`;
		const level = v <= 0 ? 0 : Math.ceil((4 * (spent.lastIndexOf(v) + 1)) / spent.length);
		return { day: i + 1, date, spend: v, income: income[i], level, due: due.has(date) };
	});
}

/** The usual running total for each day of `ym`: the median, day by day, of the `count` months before. So
 *  the rent of day 3 is in it from day 3. A shorter month keeps its last value, and the last day has the
 *  whole month. A month with no spending does not count; `months` says how many did. */
export function usualPace(rows: Txn[], ym: string, count = 3): { pace: number[]; months: number } {
	const runs: number[][] = [];
	for (let k = 1; k <= count; k++) {
		const run = cumulative(dailySpend(rows, shiftYm(ym, -k)));
		if (run[run.length - 1] > 0) runs.push(run);
	}
	if (!runs.length) return { pace: [], months: 0 };
	const n = daysInMonth(ym);
	const pace = Array.from({ length: n }, (_, i) => Math.round(median(runs.map((r) => (i === n - 1 ? r[r.length - 1] : (r[i] ?? r[r.length - 1])))) * 100) / 100);
	return { pace, months: runs.length };
}

/** "₹1,200 above usual": how a running total stands to the usual one. Within 5% it is about usual. */
export function paceWords(now: number, usual: number, money: (n: number) => string): string {
	if (Math.abs(now - usual) <= usual * 0.05) return 'About usual';
	return `${money(Math.abs(now - usual))} ${now > usual ? 'above' : 'below'} usual`;
}

/** Spent, money in and net for a month or an FY. Transfers between your own
 *  accounts are neither (only a bank charge on one counts as spent). Refunds
 *  are neither: the refund is left out, and its purchase counts only for the
 *  part not given back. `refunded` is the money refunded in the period, for
 *  information. */
export function periodSummary(rows: Txn[], p: string) {
	const map = refundedMap(rows);
	let spent = 0, income = 0, refunded = 0;
	for (const t of rows) {
		if (!inPeriod(t.date, p)) continue;
		if (isTransfer(t)) spent += feeOf(t);
		else if (isRefund(t)) refunded += t.amount > 0 ? t.amount : 0;
		else if (isRepay(t)) continue;
		else if (t.amount < 0) spent += spendOf(t, map);
		else income += t.amount;
	}
	let trips = 0;
	for (const t of rows) if (isTrip(t) && inPeriod(t.date, p)) trips += tripCostOf(t, map);
	const r = (x: number) => Math.round(x * 100) / 100;
	// spent: everyday spending (trips left out); trips: what the trips in the period cost, apart
	return { spent: r(spent), income: r(income), refunded: r(refunded), net: r(income - spent - trips), trips: r(trips) };
}

/** Money sent between your own accounts in a period (the out side of each
 *  transfer, bank charge left out): what "Spent" leaves out. */
export function transfersOut(rows: Txn[], p: string): number {
	let s = 0;
	for (const t of rows) if (isTransfer(t) && t.amount < 0 && inPeriod(t.date, p)) s += -t.amount - (t.transferFee || 0);
	return Math.round(s * 100) / 100;
}

export type Change = { name: string; amount: number; usual: number; change: number };

/** Categories ranked by how far this period moved from the usual one, both
 *  ways. A usual category with no spend this period counts as a fall. */
export function categoryChanges(list: CategorySlice[], usual: Map<string, number>): Change[] {
	const now = new Map(list.map((c) => [c.name, c.amount]));
	const names = new Set([...now.keys(), ...usual.keys()]);
	return [...names]
		.map((name) => {
			const amount = now.get(name) ?? 0;
			const u = Math.round((usual.get(name) ?? 0) * 100) / 100;
			return { name, amount, usual: u, change: Math.round((amount - u) * 100) / 100 };
		})
		.filter((c) => Math.abs(c.change) >= 1)
		.sort((a, b) => Math.abs(b.change) - Math.abs(a.change));
}

/** Top sources of money in for a period: credits that are not transfers
 *  between your own accounts and not refunds. */
export function topSources(rows: Txn[], p: string, nameOf: (t: Txn) => string, limit = 8): Payee[] {
	const by = new Map<string, Payee>();
	for (const t of rows) {
		if (!inPeriod(t.date, p) || isTransfer(t) || isRefund(t) || isRepay(t) || t.amount <= 0) continue;
		const key = t.groupKey || t.merchant;
		const cur = by.get(key) ?? { key, name: nameOf(t), amount: 0, count: 0, category: t.category || '' };
		cur.amount += t.amount;
		cur.count += 1;
		by.set(key, cur);
	}
	return [...by.values()]
		.map((x) => ({ ...x, amount: Math.round(x.amount * 100) / 100 }))
		.sort((a, b) => b.amount - a.amount)
		.slice(0, limit);
}

export type BalancePoint = { date: string; balance: number };

/** The running balance of one account over the last `days` days: the last
 *  balance of each day, oldest first. `derived`: some figures were worked
 *  out by txdb, not read from the statement. */
export function balanceSeries(rows: Txn[], accountId: string, today: string, days = 90): { points: BalancePoint[]; derived: boolean } {
	const from = new Date(new Date(today + 'T00:00:00').getTime() - days * 86_400_000).toISOString().slice(0, 10);
	const byDay = new Map<string, number>();
	let derived = false;
	// Snapshot rows are newest first; the first seen for a day is its last balance.
	for (const t of rows) {
		if (t.accountId !== accountId || t.balance == null || !t.date || t.date < from) continue;
		if (!byDay.has(t.date)) byDay.set(t.date, t.balance);
		if (t.balanceDerived) derived = true;
	}
	const points = [...byDay.entries()].map(([date, balance]) => ({ date, balance })).sort((a, b) => a.date.localeCompare(b.date));
	return { points, derived };
}

export type Owed = { person: string; amount: number; count: number; items: { id: string; date: string; share: number }[] };

/** Money people still owe me from group payments (txdb splits), largest first. */
export function owedToMe(rows: Txn[]): Owed[] {
	const by = new Map<string, Owed>();
	for (const t of rows) {
		const sp = (t as any).split as { people: { person: string; share: number; settled: boolean }[] } | undefined;
		for (const p of sp?.people ?? []) {
			if (p.settled) continue;
			const cur = by.get(p.person) ?? { person: p.person, amount: 0, count: 0, items: [] };
			cur.amount = Math.round((cur.amount + p.share) * 100) / 100;
			cur.count += 1;
			cur.items.push({ id: t.id, date: t.date, share: p.share });
			by.set(p.person, cur);
		}
	}
	return [...by.values()].sort((a, b) => b.amount - a.amount);
}

export type TripSlice = { id: number; name: string; start: string; end: string; amount: number; total: number; count: number };

/** The trips with spending in a period (a month or an FY): what their rows in the period cost me, and the
 *  whole trip's cost. Largest first. `trips` is the snapshot's list. */
export function tripsInPeriod(rows: Txn[], trips: any[], p: string): TripSlice[] {
	const refunded = refundedMap(rows);
	const by = new Map<number, { amount: number; count: number }>();
	for (const t of rows) {
		if (!isTrip(t) || !inPeriod(t.date, p)) continue;
		const v = tripCostOf(t, refunded);
		const cur = by.get(t.tripId) ?? { amount: 0, count: 0 };
		cur.amount += v;
		cur.count += 1;
		by.set(t.tripId, cur);
	}
	return (trips || [])
		.filter((t) => by.has(t.id))
		.map((t) => ({ id: t.id, name: t.name, start: t.start, end: t.end, total: t.total,
			amount: Math.round(by.get(t.id)!.amount * 100) / 100, count: by.get(t.id)!.count }))
		.sort((a, b) => b.amount - a.amount);
}

/** The part of period `p` that falls in month `ym`, as a period (the month itself when it is whole). */
export function clipToMonth(p: string, ym: string): string {
	if (!isRange(p)) return ym;
	const [a, b] = periodRange(p);
	const [ma, mb] = periodRange(ym);
	const lo = a > ma ? a : ma, hi = b < mb ? b : mb;
	return lo === ma && hi === mb ? ym : rangeOf(lo, hi);
}

/** How much of a payment is in the picked categories, 0 to 1. */
function partIn(t: Txn, picks: Pick[]): number {
	const parts: { category: string; subcategory: string; amount: number }[] = (t as any).categoryParts ?? [];
	const all = parts.reduce((s, p) => s + p.amount, 0);
	if (!picks.length || !(all > 0)) return 1;
	return parts.filter((p) => inPicks(p, picks)).reduce((s, p) => s + p.amount, 0) / all;
}

/** The two sums over a filtered list: what these payments cost (a trip's payment too) and what came in.
 *  The same rules as Home: my share of a split, less refunds; no transfers, refunds or money paid back.
 *  `picks`: the category filter. Of a bill with several categories only the parts in it count. */
export function shownSums(shown: Txn[], all: Txn[], picks: Pick[] = []): { spent: number; came: number } {
	const refunded = refundedMap(all);
	let [spent, came] = [0, 0];
	for (const t of shown) {
		if (isTransfer(t)) spent += feeOf(t);
		else if (t.amount < 0) spent += costOf(t, refunded) * partIn(t, picks);
		else if (!isRefund(t) && !isRepay(t)) came += t.amount;
	}
	return { spent: Math.round(spent * 100) / 100, came: Math.round(came * 100) / 100 };
}

/** The period goes on today: nothing comes after it yet. */
export const periodIsNow = (p: string, today: string): boolean => (isRange(p) ? periodRange(p)[1] >= today : p === (isFy(p) ? fyOf(today) : today.slice(0, 7)));

/** Two or three round amounts for the lines of a chart that goes up to `max`. */
export function axisSteps(max: number): number[] {
	if (!(max > 0)) return [];
	const unit = 10 ** Math.floor(Math.log10(max / 2));
	const step = [1, 2, 2.5, 5, 10].map((k) => k * unit).find((s) => Math.floor(max / s) <= 3) ?? max;
	return Array.from({ length: Math.floor(max / step) }, (_, i) => (i + 1) * step);
}

/** "₹940", "₹41k", "₹1.2L", "₹3Cr": for a chart, where the exact amount has no room. */
export function shortRupees(n: number): string {
	const v = Math.abs(n);
	const one = (x: number) => String(Math.round(x * 10) / 10);
	if (v < 1000) return '₹' + Math.round(v);
	if (v < 99_500) return '₹' + (v < 10_000 ? one(v / 1000) : Math.round(v / 1000)) + 'k';
	if (v < 9_950_000) return '₹' + one(v / 100_000) + 'L';
	return '₹' + one(v / 10_000_000) + 'Cr';
}

export type MonthBar = { ym: string; name: string; spent: number; days: string; future: boolean };

/** One bar for each month of a year or a range. `days` says which part of a month
 *  counts when it is not all of it ("10–30"). */
export function monthBars(rows: Txn[], p: string, today: string): MonthBar[] {
	return periodMonths(p).map((ym) => {
		const part = clipToMonth(p, ym);
		const [from, to] = periodRange(part);
		const whole = from.slice(8) === '01' && Number(to.slice(8)) === daysInMonth(ym);
		return { ym, name: monthName(ym, false).slice(0, 3), spent: periodSummary(rows, part).spent, days: whole ? '' : `${Number(from.slice(8))}–${Number(to.slice(8))}`, future: ym > today.slice(0, 7) };
	});
}
