// What the Receipts list and the link picker say about a bill: its state, its
// words, the filters and the search. Ported from the widget's Model.js.

/* eslint-disable @typescript-eslint/no-explicit-any */
type Any = any;

import { slipLines } from './bill-lines.ts';
import { kindLine, kindOf, kindTitle, needsLink, slotOf } from './kinds.ts';
import type { Delivery } from './delivery.ts';

const r2 = (n: number) => Math.round(n * 100) / 100;

export type Mark = { key: 'reading' | 'failed' | 'confirm' | 'check' | 'link' | 'linked' | 'cash' | 'ignored'; label: string; icon: string; tone: 'accent' | 'credit' | 'debit' | 'pending' | 'muted' };

/** The state of one bill, in one word. "Check": its own sums do not hold. */
export function stateMark(r: Any): Mark {
	if (r.scanning) return { key: 'reading', label: 'Reading', icon: 'clock', tone: 'muted' };
	if (r.state === 'linked') return { key: 'linked', label: 'Linked', icon: 'link', tone: 'credit' };
	if (r.state === 'cash') return { key: 'cash', label: 'Cash', icon: 'cash', tone: 'muted' };
	if (r.state === 'ignored') return { key: 'ignored', label: 'Not a bill', icon: 'ban', tone: 'muted' };
	if (r.readState === 'failed') return { key: 'failed', label: 'Not read', icon: 'warning', tone: 'debit' };
	if (r.suggestedTxn) return { key: 'confirm', label: 'Confirm', icon: 'question', tone: 'pending' };
	// Its payment comes by itself; until then there is nothing to do.
	if (kindOf(r).waits) return { key: 'link', label: 'Waiting', icon: 'clock', tone: 'muted' };
	if (!sumsHold(r)) return { key: 'check', label: 'Check', icon: 'warning', tone: 'pending' };
	return { key: 'link', label: 'To link', icon: 'link', tone: 'accent' };
}

/** The bill has a total, and its lines (if it has any) add up to it. */
export function sumsHold(r: Any): boolean {
	const s = slipLines(r);
	if (s.printed == null) return false;
	return s.empty || (s.gap != null && Math.abs(s.gap) <= s.tol && !s.taxDoubtful);
}

/** The GST on a bill: its slabs, else its one tax line, else the tax the reader found. */
export function taxTotal(r: Any): number {
	const slabs = (r.taxes ?? []).reduce((a: number, t: Any) => a + (Number(t.cgst) || 0) + (Number(t.sgst) || 0) + (Number(t.igst) || 0) + (Number(t.cess) || 0), 0);
	return r2(slabs || Number(r.tax) || Number(r.taxTotal) || 0);
}

/** An item shown cheaper than its printed price: the struck price, what it saves, and whether it is free. */
export function itemDiscount(it: Any): { original: number; saved: number; free: boolean } | null {
	if (it?.original == null) return null;
	const amount = Number(it.amount) || 0;
	const qty = Number(it.qty) || 1;
	// A weighed item (0.66 kg) prints its price for one kilo, a counted one for the line
	// (the reader multiplies an MRP printed for one piece).
	const original = r2(Number(it.original) * (Number.isInteger(qty) ? 1 : qty));
	if (!(original > amount)) return null;
	return { original, saved: r2(original - amount), free: amount === 0 };
}

/** What the bill saved: what it says itself, else the struck prices less what was charged, plus the discount. */
export function savedOn(r: Any): number {
	if (Number(r.saved) > 0) return r2(Number(r.saved));
	const items = (r.items ?? []).reduce((a: number, it: Any) => a + (itemDiscount(it)?.saved ?? 0), 0);
	const fees = (r.fees ?? []).reduce((a: number, f: Any) => a + (f.waived ? Number(f.original) || 0 : 0), 0);
	const discount = Math.abs(Number(r.discount) || 0);
	// A discount the prices already hold is the same money as the struck prices.
	return r2(fees + (slipLines(r).discountIncluded ? Math.max(items, discount) : items + discount));
}

/** The category of a bill and who chose it. The payment's own category wins once there is one. */
export function billCategory(r: Any, txn: Any = null): { category: string; subcategory: string; by: 'payment' | 'you' | 'suggested' | '' } {
	if (txn?.category) return { category: txn.category, subcategory: txn.subcategory ?? '', by: 'payment' };
	if (r.plan?.category) return { category: r.plan.category, subcategory: r.plan.subcategory ?? '', by: 'you' };
	if (r.category?.category) return { category: r.category.category, subcategory: r.category.subcategory ?? '', by: 'suggested' };
	return { category: '', subcategory: '', by: '' };
}

/** The category an item of a split payment counts in. My part is saved by category when the
 *  split is made, so a pick that is not one of those (it was changed later) is not shown. */
export function countedCategory(r: Any, txn: Any, line: number): { category: string; subcategory: string; own: boolean } {
	const key = (c: Any) => `${c?.category ?? ''}|${c?.subcategory ?? ''}`;
	const parts: Any[] = txn.categoryParts ?? [txn];
	const counted = new Set(parts.map(key));
	const pick = r.assign?.[line];
	if (pick?.category && counted.has(key(pick))) return { category: pick.category, subcategory: pick.subcategory ?? '', own: true };
	const picked = new Set(Object.values(r.assign ?? {}).filter((a: Any) => a?.category).map(key));
	const c = parts.find((p) => !picked.has(key(p))) ?? parts[0];
	return { category: c.category ?? '', subcategory: c.subcategory ?? '', own: false };
}

/** People on a bill (not you), from the payment's split, else from the picks waiting on the bill. */
export function billPeople(r: Any, txn: Any = null): string[] {
	if (txn) return (txn.split?.people ?? []).map((p: Any) => p.person);
	return [...new Set(Object.values(r.assign ?? {}).flatMap((a: Any) => a.people ?? []))] as string[];
}

export type Filter = 'arriving' | 'link' | 'owed' | 'nocat' | 'date' | 'all' | 'linked' | 'cash' | 'ignored';
export type Row = { r: Any; txn: Any; d?: Delivery | null };

/** The bill and its photo have two days, and nobody said which one counts. */
export const asksDate = (r: Any): boolean => !!r.days && !r.days.from && !r.scanning && r.state !== 'ignored';

export function inFilter({ r, txn, d }: Row, f: Filter): boolean {
	if (f === 'all') return true;
	if (f === 'arriving') return d?.state === 'waiting';
	if (f === 'link') return needsLink(r);
	if (f === 'owed') return (Number(txn?.split?.owed) || 0) > 0;
	if (f === 'nocat') return !!kindOf(r).category && r.state !== 'ignored' && !r.scanning && !billCategory(r, txn).category;
	if (f === 'date') return asksDate(r);
	return r.state === f;
}

/** Every word typed must be found in the shop, payee, platform, category, an item, a person or the total. */
export function matches({ r, txn }: Row, q: string, payee = ''): boolean {
	const words = q.trim().toLowerCase().split(/\s+/).filter(Boolean);
	if (!words.length) return true;
	const c = billCategory(r, txn);
	const hay = [r.merchant, kindTitle(r), kindLine(r), kindOf(r).label, payee, r.platform, r.orderId, r.invoiceNo, c.category, c.subcategory, ...(r.items ?? []).map((i: Any) => i.description), ...billPeople(r, txn), r.total != null ? String(r.total) : '']
		.join(' \n ')
		.toLowerCase();
	return words.every((w) => hay.includes(w.replace(/^₹/, '').replace(/(\d),(?=\d)/g, '$1')));
}

const day = (iso: string) => Date.UTC(Number(iso.slice(0, 4)), Number(iso.slice(5, 7)) - 1, Number(iso.slice(8, 10))) / 86_400_000;
/** Days from the bill to the payment (negative: paid before), or null without both dates. */
export function daysFrom(bill: string, txn: string): number | null {
	const n = day(String(txn ?? '')) - day(String(bill ?? ''));
	return Number.isFinite(n) ? n : null;
}
/** "" on the same day, else "2 days before the bill". */
export function dateNote(bill: string, txn: string): string {
	if (!bill) return 'the bill has no date';
	const d = daysFrom(bill, txn);
	if (!d) return '';
	const n = Math.abs(d);
	return `${n} day${n === 1 ? '' : 's'} ${d < 0 ? 'before' : 'after'} the bill`;
}

export type Candidate = { t: Any; diff: number; days: number | null; taken: boolean };
/** The days around a bill that the list opens with, and what each "Show more" adds. */
export const AROUND = [5, 15, 31, 92];
/** A payment with the same amount this far from the bill still counts as near it. */
const FAR = 92;
/** A total and what was paid can differ: a tip, a delivery fee, a coupon. */
const alike = (total: number) => Math.max(Math.min(20, total * 0.5), total * 0.15);
/** Days from the bill to a payment; null with no date. Two dates and no choice yet: the nearer one counts.
 *  After the choice only the bill's own date does, so an old bill is not beside the payments of today. */
function daysToBill(r: Any, t: Any): number | null {
	const dates = (r.days && !r.days.from ? [r.date, r.days.printed, r.days.photo] : [r.date]).filter(Boolean);
	return dates.map((d) => daysFrom(d, t.date)).filter((n): n is number => n != null).sort((a, b) => Math.abs(a) - Math.abs(b))[0] ?? null;
}
/** How far a payment is from the bill's time, however old the bill is; a bill with no date counts from today. */
const away = (r: Any, t: Any, today: string) => Math.abs(daysToBill(r, t) ?? daysFrom(today, t.date) ?? 9999);

/** Payments this bill could be for, all around the bill's own date: `exact`, the same amount, the nearest on top;
 *  `alike`, nearly the same amount within a month; `near`, the rest up to `around` days away, the nearest day first;
 *  `more`, how many a wider step would add; `far`, the same amount months away. */
export function linkCandidates(r: Any, txns: Any[], taken: Set<string>, today: string, around = AROUND[0]): { exact: Candidate[]; alike: Candidate[]; near: Candidate[]; more: number; far: Candidate[] } {
	const total = Math.abs(Number(r.total) || 0);
	const sign = kindOf(r).income ? 1 : -1;
	const all = txns
		.filter((t) => t.amount * sign > 0 && !t.transferId && !t.transferSelf)
		.map((t) => ({ t, diff: r2(Math.abs(Math.abs(t.amount) - total)), days: daysToBill(r, t), off: away(r, t, today), taken: taken.has(t.id) }));
	type Row = (typeof all)[number];
	const free = (a: Row, b: Row) => Number(a.taken) - Number(b.taken);
	const byDay = (a: Row, b: Row) => a.off - b.off || (total ? a.diff - b.diff : 0) || String(b.t.date).localeCompare(String(a.t.date));
	const fits = (c: Row) => total > 0 && c.diff < 0.5;
	const isAlike = (c: Row) => total > 0 && !fits(c) && c.diff <= alike(total) && c.off <= 31;
	const score = (c: Row) => c.diff / alike(total) + c.off / 31;
	const equal = all.filter(fits).sort((a, b) => free(a, b) || byDay(a, b));
	const close = all.filter(isAlike).sort((a, b) => free(a, b) || score(a) - score(b)).slice(0, 8);
	const exact = equal.filter((c) => c.off <= FAR).slice(0, 12);
	// What no other list shows is still here, by its day: a payment never goes away.
	const shown = new Set([...exact, ...close]);
	const rest = all.filter((c) => !shown.has(c) && !(fits(c) && c.off > FAR)).sort((a, b) => byDay(a, b));
	const near = rest.filter((c) => c.off <= around);
	const next = AROUND.find((n) => n > around && rest.some((c) => c.off > around && c.off <= n));
	return {
		exact,
		alike: close,
		near,
		more: next ? rest.filter((c) => c.off > around && c.off <= next).length : 0,
		far: equal.filter((c) => c.off > FAR)
	};
}
/** What a search finds, in any month: the nearest to the bill's own date on top. */
export function searchCandidates(r: Any, txns: Any[], taken: Set<string>, today: string): Candidate[] {
	const total = Math.abs(Number(r.total) || 0);
	return txns
		.map((t) => ({ t, diff: r2(Math.abs(Math.abs(t.amount) - total)), days: daysToBill(r, t), off: away(r, t, today), taken: taken.has(t.id) }))
		.sort((a, b) => a.off - b.off || a.diff - b.diff)
		.slice(0, 60);
}

/** Bills that can be joined to this one, the nearest day first: not two that have
 *  different payments, and not one that is no bill. */
export function joinCandidates(r: Any, all: Any[]): Any[] {
	const away = (x: Any) => Math.abs(daysFrom(r.date, x.date) ?? 9999);
	return all
		.filter((x) => x.id !== r.id && kindOf(x).joins && !x.scanning && x.state !== 'ignored' && !(r.transactionId && x.transactionId && r.transactionId !== x.transactionId))
		.sort((a, b) => away(a) - away(b));
}

/** Payments that have a bill in the same place already (`slotOf`). */
export function takenFor(r: Any, byTxn: Record<string, Any[]>): Set<string> {
	return new Set(Object.entries(byTxn).filter(([, list]) => list.some((x) => x.id !== r.id && slotOf(x) === slotOf(r))).map(([id]) => id));
}

/** Banks not fetched since the bill's date: its payment may not be in yet. */
export function notFetchedSince(date: string, lastFetched: Record<string, string>): string[] {
	if (!date) return [];
	return Object.entries(lastFetched ?? {})
		.filter(([, at]) => String(at).slice(0, 10) < date)
		.map(([bank]) => bank);
}
