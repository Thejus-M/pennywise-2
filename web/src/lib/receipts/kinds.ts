// What a bill photo can be, and what the bill window shows for each kind. One
// table, so a new kind is one row here and one body in `kinds/`. The rules of
// money and linking are in the server (`crates/core/src/bill_kind.rs`).

/* eslint-disable @typescript-eslint/no-explicit-any */
import { grouped } from '../format.ts';
type Any = any;

import type { IconName } from '#lib/ui/Icon.svelte';

export type KindId = 'bill' | 'upi' | 'salary' | 'train' | 'movie' | 'petrol';
export type KindInfo = {
	id: KindId;
	/** "Salary slip" */
	label: string;
	/** Its name in the menu, when that says more. */
	pick?: string;
	icon: IconName;
	/** The word of the first tab on a phone. */
	tab: string;
	/** What the picker of its payment asks. */
	ask: string;
	/** Its payment is money in. */
	income?: boolean;
	/** It is on the printed paper: items, charges, tax, sums. */
	paper?: boolean;
	/** Other photos can join it, and it can wait for a delivery. */
	joins?: boolean;
	/** It can be shared with people. */
	split?: boolean;
	/** Its payment has a category from it. */
	category?: boolean;
	/** Nothing to do until its payment comes: not counted in "To link". */
	waits?: boolean;
};

export const KINDS: KindInfo[] = [
	{ id: 'bill', label: 'Shop bill', pick: 'Shop or petrol bill', icon: 'receipt', tab: 'Bill', ask: 'Which payment was this for?', paper: true, joins: true, split: true, category: true },
	{ id: 'upi', label: 'UPI payment', icon: 'phone', tab: 'Slip', ask: 'Which payment is on this screen?', split: true, category: true },
	{ id: 'salary', label: 'Salary slip', icon: 'briefcase', tab: 'Salary', ask: 'Which money in is this salary?', income: true, waits: true },
	{ id: 'train', label: 'Train ticket', icon: 'train', tab: 'Ticket', ask: 'Which payment bought this ticket?', category: true },
	{ id: 'movie', label: 'Movie ticket', icon: 'film', tab: 'Ticket', ask: 'Which payment bought these tickets?', paper: true, split: true, category: true },
	{ id: 'petrol', label: 'Petrol dashboard', icon: 'fuel', tab: 'Dashboard', ask: 'Which payment was for the petrol?', waits: true }
];

const BY = new Map(KINDS.map((k) => [k.id as string, k]));
/** The slip of a petrol pump: a shop bill with its own name. */
const PUMP: KindInfo = { ...KINDS[0], label: 'Petrol bill', icon: 'fuel' };
/** The kind of a bill. One read before there were kinds is a shop bill. */
export const kindOf = (r: Any): KindInfo => {
	const k = BY.get(String(r?.kind ?? '')) ?? KINDS[0];
	return k.id === 'bill' && r?.fuel ? PUMP : k;
};

/** A bill that still needs the user to find its payment. */
export const needsLink = (r: Any): boolean => r.state === 'unmatched' && (!kindOf(r).waits || !!r.suggestedTxn);

/** Which place on a payment a bill takes: a UPI screen or a dashboard photo leaves room for the shop's own bill. */
export const slotOf = (r: Any): 'bill' | 'upi' | 'petrol' => (r.kind === 'upi' || r.kind === 'petrol' ? r.kind : 'bill');

/** The bill whose items and shares belong to the payment: the shop's own, else a UPI screen that names what was bought. */
export function mainBill(list: Any[]): Any | null {
	return list.find((r) => slotOf(r) === 'bill') ?? list.find((r) => r.kind === 'upi' && r.items?.length) ?? null;
}

const month = new Intl.DateTimeFormat('en-GB', { month: 'long', year: 'numeric', timeZone: 'UTC' });
/** "2026-11" as "November 2026". */
export const monthName = (m: string | null | undefined): string => (/^\d{4}-\d{2}$/.test(m ?? '') ? month.format(new Date(m + '-01T00:00:00Z')) : '');

/** What to call it in a list or a title, when the kind says it better than the shop's name. */
export function kindTitle(r: Any): string {
	const t = r.ticket ?? {};
	if (r.kind === 'upi' && r.merchant) return `To ${r.merchant}`;
	if (r.kind === 'train' && t.from && t.to) return `${t.from} – ${t.to}`;
	if (r.kind === 'movie' && t.film) return t.film;
	if (r.kind === 'petrol') return 'Petrol photo';
	return r.merchant || '';
}

/** The one line under the title in the list. */
export function kindLine(r: Any): string {
	const t = r.ticket ?? {};
	const list = (xs: (string | null | undefined | false)[]) => xs.filter(Boolean).join(', ');
	switch (r.kind) {
		case 'upi':
			return r.upi?.remark || 'UPI payment';
		case 'salary':
			return list(['Salary', monthName(r.salary?.month)]);
		case 'train':
			return list(['Train ticket', t.class, t.train_name]);
		case 'movie':
			return list([r.merchant, t.seats && `seats ${t.seats}`]) || 'Movie ticket';
		case 'petrol':
			if (noDashboard(r)) return 'No dashboard was found in this photo';
			return r.trip?.trip_tenths != null ? `Trip meter ${km(r.trip.trip_tenths)} km` : 'Petrol dashboard';
		default:
			return r.fuel && r.items?.length ? `${litres(Number(r.items[0].qty) * 1000)} of ${String(r.items[0].description || 'petrol').toLowerCase()}` : '';
	}
}

/** A dashboard photo with nothing of a dashboard on it: neither the trip, the total km nor the fuel blocks. */
export const noDashboard = (r: Any): boolean => r?.kind === 'petrol' && !r.scanning && r.trip?.trip_tenths == null && r.trip?.odometer_km == null && r.trip?.fuel_bars == null;

/** 3470 ml as "3.47 litres". */
export const litres = (ml: number): string => `${Math.round(ml) / 1000} litres`;

/** Tenths of a km as "157.7". */
export const km = (tenths: number): string => grouped(tenths / 10, 1);

/** "000011112222" as "0000 1111 2222". */
export const spaced = (d: string | null | undefined): string => (d ?? '').replace(/(\d{4})(?=\d)/g, '$1 ');
