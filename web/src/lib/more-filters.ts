// The filter parts that the widget's model does not have: what a payment is (petrol, a movie, a shop
// bill, ...), and whether it is shared, has a note or is in a trip. Pure functions.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { kindOf } from '#lib/receipts/kinds.ts';
import type { IconName } from '#lib/ui/Icon.svelte';
import { isPetrol } from '#lib/vehicles/vehicles.ts';

export const FILTER_KINDS: { id: string; label: string; icon: IconName }[] = [
	{ id: 'petrol', label: 'Petrol', icon: 'fuel' },
	{ id: 'movie', label: 'Movie', icon: 'film' },
	{ id: 'train', label: 'Train', icon: 'train' },
	{ id: 'bill', label: 'Shop bill', icon: 'receipt' },
	{ id: 'upi', label: 'UPI slip', icon: 'phone' },
	{ id: 'salary', label: 'Salary slip', icon: 'briefcase' },
	{ id: 'card', label: 'Card bill payment', icon: 'card' },
	{ id: 'none', label: 'No photo', icon: 'ban' }
];
const IDS = FILTER_KINDS.map((k) => k.id);

/** The yes-or-no parts, as the "Show" filter lists them. */
export const MORE_PARTS = [
	{ part: 'shared', title: 'Split', options: [{ value: 'yes', label: 'Split' }, { value: 'no', label: 'Not split' }] },
	{ part: 'note', title: 'Note', options: [{ value: 'yes', label: 'Has a note' }, { value: 'no', label: 'No note' }] },
	{ part: 'trip', title: 'Trip', options: [{ value: 'yes', label: 'In a trip' }, { value: 'no', label: 'In no trip' }] }
];

/** `kinds` as it stands in the filter and in the address ("petrol,movie") -> a clean list. */
export const kindList = (v: unknown): string[] => (typeof v === 'string' ? IDS.filter((k) => v.split(',').includes(k)) : []);
export const toggleKind = (v: unknown, id: string): string => {
	const on = kindList(v);
	return IDS.filter((k) => (k === id ? !on.includes(k) : on.includes(k))).join(',') || 'any';
};

export type MoreCtx = { receipts: Record<string, any[]>; notes: Record<string, string> };

/** Everything a payment is: its photos say so, or its category (a petrol payment needs no photo). */
export function kindsOfTxn(t: any, receipts: any[] = []): string[] {
	const words = `${t.category ?? ''} ${t.subcategory ?? ''}`;
	const out = new Set<string>(receipts.map((r) => kindOf(r).id));
	if (isPetrol(t, receipts)) out.add('petrol');
	if (/\b(movies?|cinema)\b/i.test(words)) out.add('movie');
	if (/\b(trains?|railways?)\b/i.test(words)) out.add('train');
	if (t.cardBill || /\bcredit card (bill|payment)s?\b/i.test(words)) out.add('card');
	if (!receipts.length) out.add('none');
	return [...out];
}

const yes = (part: string, t: any, x: MoreCtx) =>
	part === 'shared' ? !!t.split : part === 'note' ? !!x.notes[t.id]?.trim() : !!t.tripId;

export function moreFilter(rows: any[], f: any, x: MoreCtx): any[] {
	const kinds = kindList(f.kinds);
	const parts = MORE_PARTS.filter((p) => f[p.part] === 'yes' || f[p.part] === 'no');
	if (!kinds.length && !parts.length) return rows;
	return rows.filter(
		(t) => parts.every((p) => yes(p.part, t, x) === (f[p.part] === 'yes')) && (!kinds.length || kindsOfTxn(t, x.receipts[t.id]).some((k) => kinds.includes(k)))
	);
}

/** The chips of these parts; `more:` ids are taken off by `removeMore`. */
export function moreChips(f: any): { id: string; label: string }[] {
	return [
		...kindList(f.kinds).map((k) => ({ id: 'more:kinds:' + k, label: FILTER_KINDS.find((x) => x.id === k)!.label })),
		...MORE_PARTS.flatMap((p) => p.options.filter((o) => o.value === f[p.part]).map((o) => ({ id: 'more:' + p.part, label: o.label })))
	];
}
export function removeMore(f: any, id: string): any {
	const [, part, kind] = id.split(':');
	return { ...f, [part]: kind ? toggleKind(f.kinds, kind) : 'any' };
}
