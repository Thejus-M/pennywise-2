// The user's vehicles: which payments are petrol, and what a vehicle costs. Pure functions.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { noDashboard } from '#lib/receipts/kinds.ts';
import type { IconName } from '#lib/ui/Icon.svelte';

export type Vehicle = {
	id: string; name: string; kind: string; model: string | null; plate: string | null; fuel: string | null;
	tank_ml: number | null; year: number | null; picture: string | null; about: string | null; source_url: string | null; txns: string[];
};
export const KINDS: { id: string; label: string; icon: IconName }[] = [
	{ id: 'car', label: 'Car', icon: 'car' },
	{ id: 'bike', label: 'Bike', icon: 'bike' },
	{ id: 'scooter', label: 'Scooter', icon: 'scooter' },
	{ id: 'other', label: 'Other', icon: 'fuel' }
];
export const FUELS = [['petrol', 'Petrol'], ['diesel', 'Diesel'], ['cng', 'CNG'], ['electric', 'Electric']] as const;
export const iconOf = (kind: string): IconName => KINDS.find((k) => k.id === kind)?.icon ?? 'fuel';
export const photoOf = (v: Vehicle): string => (v.picture ? `/api/v1/vehicles/${v.id}/photo?v=${v.picture}` : '');

/** The model, the year and the number plate, whatever is known. */
export const lineOf = (v: Vehicle): string => [v.model?.trim().toLowerCase() === v.name.trim().toLowerCase() ? null : v.model, v.year, v.plate].filter(Boolean).join(' · ');
const STATES: Record<string, string> = {
	AN: 'Andaman and Nicobar', AP: 'Andhra Pradesh', AR: 'Arunachal Pradesh', AS: 'Assam', BR: 'Bihar', CG: 'Chhattisgarh', CH: 'Chandigarh', DD: 'Dadra, Nagar Haveli, Daman and Diu',
	DL: 'Delhi', GA: 'Goa', GJ: 'Gujarat', HP: 'Himachal Pradesh', HR: 'Haryana', JH: 'Jharkhand', JK: 'Jammu and Kashmir', KA: 'Karnataka', KL: 'Kerala', LA: 'Ladakh', LD: 'Lakshadweep',
	MH: 'Maharashtra', ML: 'Meghalaya', MN: 'Manipur', MP: 'Madhya Pradesh', MZ: 'Mizoram', NL: 'Nagaland', OD: 'Odisha', OR: 'Odisha', PB: 'Punjab', PY: 'Puducherry', RJ: 'Rajasthan',
	SK: 'Sikkim', TG: 'Telangana', TN: 'Tamil Nadu', TR: 'Tripura', TS: 'Telangana', UK: 'Uttarakhand', UA: 'Uttarakhand', UP: 'Uttar Pradesh', WB: 'West Bengal'
};
/** Where a number plate was registered: "Kerala, RTO 07". Read from its letters here; nothing is looked up. */
export function placeOf(plate: string | null): string {
	const p = (plate ?? '').toUpperCase().replace(/[^A-Z0-9]/g, '');
	if (/^\d{2}BH\d{4}[A-Z]{1,2}$/.test(p)) return 'Bharat series, all of India';
	const m = /^([A-Z]{2})(\d{1,2})[A-Z]{0,3}\d{1,4}$/.exec(p);
	return m && STATES[m[1]] ? `${STATES[m[1]]}, RTO ${m[2].padStart(2, '0')}` : '';
}
/** The fuel and the tank, whatever is known. */
export const factsOf = (v: Vehicle): string => [FUELS.find(([id]) => id === v.fuel)?.[1], v.tank_ml ? `${v.tank_ml / 1000} L tank` : '', placeOf(v.plate)].filter(Boolean).join(' · ');

/** Money paid for petrol: its category says so, or the photo of a pump's slip or a dashboard. */
export function isPetrol(t: any, receipts: any[] = []): boolean {
	if (!(t.amount < 0) || t.transferId || t.transferSelf || t.refundOf !== undefined || /surcharge/i.test(t.merchant ?? '')) return false;
	return /\b(petrol|fuel|diesel)\b/i.test(`${t.category ?? ''} ${t.subcategory ?? ''}`) || receipts.some((r) => r.kind === 'petrol' || !!r.fuel);
}

/** The photos that the petrol card tells: the pump's slip and the dashboard, each when it was read. */
export type FuelPhotos = { slip: any | null; dash: any | null };
/** Null: nothing for a card, the payment shows as any other one. */
export function fuelPhotos(t: any, bills: any[]): FuelPhotos | null {
	if (!isPetrol(t, bills)) return null;
	const read = bills.filter((r) => !r.scanning && r.readState !== 'failed');
	// A slip with more than the petrol on it (oil, a bottle of water) shows as the bill it is.
	const slip = read.find((r) => r.kind !== 'petrol' && r.fuel && (r.items ?? []).length <= 1) ?? null;
	const dash = read.find((r) => r.kind === 'petrol' && !noDashboard(r)) ?? null;
	return slip || dash || t.fuelBack ? { slip, dash } : null;
}

const paise = (n: number) => Math.round(n * 100) / 100;
/** The card's 1% on this petrol payment that has not come back: how much, and whether it is late (after 40 days).
 *  Only the pump's slip can tell that the 1% was taken. Null: nothing is missing. */
export function dueOf(t: any, bills: any[], today: string): { amount: number; late: boolean } | null {
	const slip = bills.find((r) => r.fuel && r.total > 0);
	if (!slip || t.fuelBack || !(t.amount < 0)) return null;
	const paid = -t.amount;
	if (![1.01, 1.0118].some((k) => Math.abs(paid - slip.total * k) <= 0.0201)) return null;
	return { amount: paise(slip.total / 100), late: (Date.parse(today) - Date.parse(t.date)) / 86_400_000 > 40 };
}

/** One petrol payment, with what its dashboard photo and its slip say. */
export type Fill = {
	t: any; /** Paid less what came back. */ net: number; due: ReturnType<typeof dueOf>; litres: number | null; km: number | null; perKm: number | null; kmPerLitre: number | null;
	odometer: number | null; bars: number | null; most: number | null; dash: boolean; slip: boolean;
};
/** The petrol payments of a vehicle, in the order of `rows`. */
export function fillsOf(rows: any[], receiptsOf: (id: string) => any[], today: string): Fill[] {
	return rows.filter((t) => isPetrol(t, receiptsOf(t.id))).map((t) => {
		const bills = receiptsOf(t.id);
		// The dashboard and the slip of one fill say the same: the first one that knows.
		const first = (f: (r: any) => number | null | undefined) => bills.map(f).find((x) => x != null) ?? null;
		const net = paise(Math.max(0, -t.amount - (t.refundedAmount ?? 0)));
		const [ml, tenths, each] = [first((r) => r.facts?.litres_ml), first((r) => r.facts?.since?.km_tenths), first((r) => r.facts?.since?.km_per_litre_tenths)];
		return {
			t, net, due: dueOf(t, bills, today), litres: ml == null ? null : ml / 1000, km: tenths ? tenths / 10 : null, perKm: tenths ? net / (tenths / 10) : null, kmPerLitre: each == null ? null : each / 10,
			odometer: first((r) => r.trip?.odometer_km), bars: first((r) => r.trip?.fuel_bars), most: first((r) => r.trip?.fuel_max), dash: bills.some((r) => r.kind === 'petrol'), slip: bills.some((r) => !!r.fuel)
		};
	});
}

/** What the petrol bar on each dashboard photo says was left in the tank, newest first.
 *  `litres` here is what was left, about: the bar is coarse. */
export const leftOf = (fills: Fill[], tankMl: number | null): (Fill & { bars: number; most: number; litres: number | null })[] =>
	fills.flatMap((f) => (f.bars === null || !f.most || f.bars > f.most ? [] : [{ ...f, bars: f.bars, most: f.most, litres: tankMl ? (tankMl / 1000) * (f.bars / f.most) : null }]));

export type Costs = { petrol: number; other: number; fills: number; litres: number; perKm: number | null; kmPerLitre: number | null; odometer: number | null };
const mid = (a: (number | null)[]): number | null => {
	const s = a.filter((x): x is number => x !== null).sort((x, y) => x - y);
	return s.length ? (s[(s.length - 1) >> 1] + s[s.length >> 1]) / 2 : null;
};
/** What these payments of one vehicle say. The cost for a km and the km for a litre are the middle of its fills. */
export function costsOf(rows: any[], receiptsOf: (id: string) => any[], costOf: (t: any) => number): Costs {
	const fills = fillsOf(rows, receiptsOf, '');
	const petrol = new Set(fills.map((f) => f.t));
	const odo = fills.map((f) => f.odometer).filter((x): x is number => x !== null);
	return {
		petrol: paise(fills.reduce((n, f) => n + costOf(f.t), 0)),
		other: paise(rows.reduce((n, t) => n + (petrol.has(t) ? 0 : costOf(t)), 0)),
		fills: fills.length,
		litres: fills.reduce((n, f) => n + (f.litres ?? 0), 0),
		perKm: mid(fills.map((f) => f.perKm)),
		kmPerLitre: mid(fills.map((f) => f.kmPerLitre)),
		odometer: odo.length ? Math.max(...odo) : null
	};
}

/** A photo made small, as a JPEG: no place and no camera data stays in it. */
export async function smallPhoto(file: Blob, max = 1100): Promise<Blob> {
	const img = await createImageBitmap(file);
	const k = Math.min(1, max / Math.max(img.width, img.height));
	const c = Object.assign(document.createElement('canvas'), { width: Math.round(img.width * k), height: Math.round(img.height * k) });
	c.getContext('2d')!.drawImage(img, 0, 0, c.width, c.height);
	img.close();
	return new Promise((ok, no) => c.toBlob((b) => (b ? ok(b) : no(new Error('This photo cannot be read.'))), 'image/jpeg', 0.85));
}
