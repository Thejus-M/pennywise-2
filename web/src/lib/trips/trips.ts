// Small helpers for the Trips screens: dates, quick picks, how many payments a trip takes, wording.
/* eslint-disable @typescript-eslint/no-explicit-any */

import { monthOf } from '../format.ts';

const iso = (d: Date) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
const parse = (s: string) => {
	const [y, m, d] = s.split('-').map(Number);
	return new Date(y, m - 1, d);
};
export const addDays = (s: string, n: number) => {
	const d = parse(s);
	d.setDate(d.getDate() + n);
	return iso(d);
};

/** Quick date picks from `today`: this weekend (Sat–Sun, or the rest of it), next week (Mon–Sun). */
export function quickRanges(today: string): { label: string; start: string; end: string }[] {
	const t = parse(today);
	const dow = t.getDay(); // 0 Sun … 6 Sat
	const sat = dow === 0 ? addDays(today, -1) : addDays(today, (6 - dow) % 7);
	const weekendStart = dow === 6 || dow === 0 ? today : sat;
	const sun = dow === 0 ? today : addDays(sat, 1);
	const nextMon = addDays(today, ((8 - dow) % 7) || 7);
	return [
		{ label: 'This weekend', start: weekendStart, end: sun },
		{ label: 'Next week', start: nextMon, end: addDays(nextMon, 6) }
	];
}

/** Payments (money out, not a transfer, not a refund credit) in [start, end] that are in no other trip. */
export function paymentsIn(transactions: any[], start: string, end: string, skipTrip: number | null = null): any[] {
	if (!start || !end || start > end) return [];
	return transactions.filter(
		(t) =>
			t.amount < 0 && !t.transferId && !t.transferSelf && t.refundOf === undefined && t.date >= start && t.date <= end &&
			(t.tripId === undefined || t.tripId === null || t.tripId === skipTrip)
	);
}

/** The other trip these dates overlap, if any. */
export const overlapOf = (trips: any[], start: string, end: string, skip: number | null = null) =>
	start && end ? (trips.find((t) => t.id !== skip && t.start <= end && t.end >= start) ?? null) : null;

/** "12–18 Dec", "28 Nov – 3 Dec", with the year when it is not this year. */
export function rangeLabel(start: string, end: string, thisYear: number): string {
	const a = parse(start), b = parse(end);
	const mon = (d: Date) => monthOf(iso(d), true);
	const yr = (d: Date) => (d.getFullYear() !== thisYear ? ' ' + d.getFullYear() : '');
	if (start === end) return `${a.getDate()} ${mon(a)}${yr(a)}`;
	if (a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth()) return `${a.getDate()}–${b.getDate()} ${mon(b)}${yr(b)}`;
	if (a.getFullYear() === b.getFullYear()) return `${a.getDate()} ${mon(a)} – ${b.getDate()} ${mon(b)}${yr(b)}`;
	return `${a.getDate()} ${mon(a)} ${a.getFullYear()} – ${b.getDate()} ${mon(b)} ${b.getFullYear()}`;
}

/** The one line under a trip's name: "Day 3 of 7", "In 12 days · 7 days", "7 days". */
export function whenLabel(t: any): string {
	if (t.status === 'now') return `Day ${t.dayOf} of ${t.days}`;
	if (t.status === 'planned') return `${t.startsIn === 0 ? 'Starts today' : t.startsIn === 1 ? 'Tomorrow' : `In ${t.startsIn} days`} · ${t.days} ${t.days === 1 ? 'day' : 'days'}`;
	return `${t.days} ${t.days === 1 ? 'day' : 'days'}`;
}

/** Spent against the budget: share 0..1 for the bar, and the tone. */
export function budgetBar(spent: number, budget: number | null | undefined): { pct: number; tone: 'ok' | 'near' | 'over' | 'none' } {
	if (!budget) return { pct: 0, tone: 'none' };
	const r = spent / budget;
	return { pct: Math.max(0, Math.min(1, r)), tone: r > 1 ? 'over' : r > 0.85 ? 'near' : 'ok' };
}
