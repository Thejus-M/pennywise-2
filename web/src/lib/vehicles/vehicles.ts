// The user's vehicles: which payments are petrol, and what a vehicle costs. Pure functions.
/* eslint-disable @typescript-eslint/no-explicit-any */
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
export const lineOf = (v: Vehicle): string => [v.model, v.year, v.plate].filter(Boolean).join(' · ');
/** The fuel and the tank, whatever is known. */
export const factsOf = (v: Vehicle): string => [FUELS.find(([id]) => id === v.fuel)?.[1], v.tank_ml ? `${v.tank_ml / 1000} L tank` : ''].filter(Boolean).join(' · ');

/** Money paid for petrol: its category says so, or the photo of a pump's slip or a dashboard. */
export function isPetrol(t: any, receipts: any[] = []): boolean {
	if (!(t.amount < 0) || t.transferId || t.transferSelf || t.refundOf !== undefined) return false;
	return /\b(petrol|fuel|diesel)\b/i.test(`${t.category ?? ''} ${t.subcategory ?? ''}`) || receipts.some((r) => r.kind === 'petrol' || !!r.fuel);
}

export type Costs = { petrol: number; other: number; fills: number; litres: number; perKm: number | null; kmPerLitre: number | null; odometer: number | null };
const mid = (a: number[]): number | null => {
	const s = [...a].sort((x, y) => x - y);
	return s.length ? (s[(s.length - 1) >> 1] + s[s.length >> 1]) / 2 : null;
};
/** What these payments of one vehicle say. The cost for a km and the km for a litre are the middle of its fills. */
export function costsOf(rows: any[], receiptsOf: (id: string) => any[], costOf: (t: any) => number): Costs {
	const c: Costs = { petrol: 0, other: 0, fills: 0, litres: 0, perKm: null, kmPerLitre: null, odometer: null };
	const [km, litre]: number[][] = [[], []];
	for (const t of rows) {
		const bills = receiptsOf(t.id);
		if (!isPetrol(t, bills)) {
			c.other += costOf(t);
			continue;
		}
		c.petrol += costOf(t);
		c.fills++;
		// The dashboard and the slip of one fill say the same: the first one that knows.
		const first = (f: (r: any) => number | null | undefined) => bills.map(f).find((x) => x != null) ?? null;
		c.litres += (first((r) => r.facts?.litres_ml) ?? 0) / 1000;
		const [a, b, o] = [first((r) => r.facts?.since?.per_km_minor), first((r) => r.facts?.since?.km_per_litre_tenths), first((r) => r.trip?.odometer_km)];
		if (a != null) km.push(a / 100);
		if (b != null) litre.push(b / 10);
		if (o != null) c.odometer = Math.max(c.odometer ?? 0, o);
	}
	c.perKm = mid(km);
	c.kmPerLitre = mid(litre);
	return c;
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
