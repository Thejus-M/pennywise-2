// The vehicle of a petrol payment: asked for with one tap, never picked by the app. Made-up data only.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, tick } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/vehicles'), params: {}, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import { costsOf, dueOf, fillsOf, isPetrol, leftOf } from './vehicles.ts';
import VehicleTag from './VehicleTag.svelte';
import Cluster from './Cluster.svelte';

const car: any = { id: 'c', name: 'Car', kind: 'car', model: 'Demo Hatch', plate: null, fuel: null, tank_ml: null, year: null, picture: null, about: null, source_url: null, txns: [] };
const bike: any = { ...car, id: 'b', name: 'Bike', kind: 'bike', model: null, txns: ['old'] };
const pay = (id: string, o: any = {}) => ({ id, date: '2026-12-02', amount: -300, category: 'Transport', subcategory: 'Fuel', ...o });
const settle = async () => { for (let i = 0; i < 6; i++) await tick(); flushSync(); };
const chips = () => [...document.querySelectorAll('.chip')].map((x) => x.textContent!.trim());
let w: any;
beforeEach(() => {
	document.body.innerHTML = '';
	store.offline = false; store.toasts = [];
	store.snap = { transactions: [pay('a'), pay('old', { vehicleId: 'b' }), pay('tea', { category: 'Food Out', subcategory: '' })], vehicles: [car, bike], trips: [], receipts: [], recurring: [], cards: [], failed: [], receiptCategories: [], people: [] } as any;
	w = vi.spyOn(store, 'write').mockResolvedValue({ cmd: 'c1', payments: 1 });
	w.mockClear();
});
const show = (i: number) => mount(VehicleTag, { target: document.body, props: { t: store.transactions[i] } });

test('petrol with no vehicle asks; one tap answers', async () => {
	show(0); await settle();
	expect(chips()).toEqual(['Car', 'Bike']);
	expect(w).not.toHaveBeenCalled();
	(document.querySelector('.chip') as HTMLElement).click(); await settle();
	expect(w.mock.calls[0][0]).toEqual(['vehicle-tag', 'c', 'a']);
	const after = w.mock.calls[0][1](store.snap);
	expect(after.transactions[0].vehicleId).toBe('c');
	expect(after.vehicles.map((x: any) => x.txns)).toEqual([['a'], ['old']]);
});
test('a vehicle that is set shows by itself and can be changed or taken away', async () => {
	show(1); await settle();
	expect(chips()).toEqual([]);
	(document.querySelector('.on') as HTMLElement).click(); await settle();
	expect(chips()).toEqual(['Car', 'Bike', 'None']);
	([...document.querySelectorAll('.chip')].at(-1) as HTMLElement).click(); await settle();
	expect(w.mock.calls[0][0]).toEqual(['vehicle-tag', '', 'old']);
});
test('another payment shows nothing, and no vehicles means one button', async () => {
	show(2); await settle();
	expect(document.body.textContent!.trim()).toBe('');
	store.snap = { ...store.snap, vehicles: [] } as any;
	show(0); await settle();
	expect(chips()).toEqual(['Add your vehicle']);
});
test('what is petrol, and what the fills say', () => {
	expect(isPetrol(pay('x'))).toBe(true);
	expect(isPetrol(pay('x', { category: 'Bills', subcategory: '' }), [{ kind: 'petrol' }])).toBe(true);
	expect(isPetrol(pay('x', { amount: 300 }))).toBe(false);
	expect(isPetrol(pay('x', { transferId: 'a>b' }))).toBe(false);
	const fact = (km: number | null, litre: number | null) => [{ kind: 'petrol', facts: { litres_ml: 3000, since: km === null ? null : { km_tenths: 300_000 / km, km_per_litre_tenths: litre } }, trip: { odometer_km: 5000 + (km ?? 0) } }];
	const bills: Record<string, any[]> = { a: fact(200, 450), b: fact(240, 470), c: fact(null, null) };
	const rows = [pay('a'), pay('b'), pay('c'), pay('wash', { category: 'Repairs', subcategory: '', amount: -500 })];
	expect(costsOf(rows, (id) => bills[id] ?? [], (t) => -t.amount)).toEqual({ petrol: 900, other: 500, fills: 3, litres: 9, perKm: 2.2, kmPerLitre: 46, odometer: 5240 });
});
test('the 1% of the card: due only when the slip shows it, late after 40 days, never twice', () => {
	const slip = [{ kind: 'bill', fuel: { pump: '1' }, total: 500 }];
	const t = (amount: number, more = {}) => pay('x', { amount, date: '2026-12-01', ...more });
	expect(dueOf(t(-505), slip, '2026-12-10')).toEqual({ amount: 5, late: false });
	expect(dueOf(t(-505.9), slip, '2027-01-12')).toEqual({ amount: 5, late: true });
	expect(dueOf(t(-500), slip, '2026-12-10')).toBe(null);
	expect(dueOf(t(-505), [], '2026-12-10')).toBe(null);
	expect(dueOf(t(-505, { fuelBack: 5 }), slip, '2026-12-10')).toBe(null);
});
test('a line for the surcharge is not petrol', () => {
	expect(isPetrol(pay('x', { merchant: 'Fuel Surcharge for trxn dated 01-DEC-2026' }))).toBe(false);
});
test('the petrol bar of each dashboard photo is kept: what was left then, newest first', async () => {
	const rows = [pay('n', { date: '2026-12-21' }), pay('m', { date: '2026-12-10' }), pay('o')];
	const dash: any = { n: [{ kind: 'petrol', trip: { fuel_bars: 2, fuel_max: 5 } }], m: [], o: [{ kind: 'petrol', trip: { fuel_bars: 0, fuel_max: 5 } }] };
	const of = (id: string) => dash[id];
	expect(leftOf(fillsOf(rows, of, '2026-12-25'), 5000).map((f) => [f.t.id, f.bars, f.most, f.litres])).toEqual([['n', 2, 5, 2], ['o', 0, 5, 0]]);
	expect(leftOf(fillsOf(rows, of, '2026-12-25'), null)[0].litres).toBeNull();
	mount(Cluster, { target: document.body, props: { v: { ...bike, tank_ml: 5000 }, rows, c: costsOf(rows, of, (t) => -t.amount), bills: of, onedit: () => {} } }); await settle();
	expect(document.querySelector('.tank p')!.textContent).toContain('2 of 5 bars left');
	expect(document.querySelector('.tank p')!.textContent).toContain('about 2 L');
	expect([...document.querySelectorAll('.tank .cells')].map((x) => x.querySelectorAll('.on').length)).toEqual([0, 2]);
});

test('a number plate says its state and its RTO', async () => {
	const { placeOf } = await import('./vehicles.ts');
	expect(['KL 07 AB 1234', 'dl-3c-ab-1234', '22 BH 1234 AA', 'XX 01 A 1', 'hello', null].map(placeOf)).toEqual(['Kerala, RTO 07', 'Delhi, RTO 03', 'Bharat series, all of India', '', '', '']);
});

test('a petrol payment takes its slip and its dashboard into one card; what is not clear stays outside', async () => {
	const { fuelPhotos } = await import('./vehicles.ts');
	const t = { amount: -404.76, category: 'Transport', subcategory: 'Petrol' };
	const slip = { id: 's', kind: 'bill', fuel: {}, items: [{ description: 'Petrol' }], total: 400.75 };
	const dash = { id: 'd', kind: 'petrol', trip: { trip_tenths: 1323 } };
	expect(fuelPhotos(t, [dash, slip])).toEqual({ slip, dash });
	expect(fuelPhotos(t, [{ ...slip, scanning: true }, dash])).toEqual({ slip: null, dash });
	expect(fuelPhotos(t, [{ ...slip, items: [{}, {}] }])).toBeNull();
	expect(fuelPhotos(t, [{ id: 'n', kind: 'petrol', trip: {} }])).toBeNull();
	expect(fuelPhotos({ ...t, fuelBack: 4 }, [])).toEqual({ slip: null, dash: null });
	expect(fuelPhotos({ amount: -90, category: 'Food Out' }, [])).toBeNull();
});
