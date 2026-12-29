// The first look: the order, the reasons, the way of a photo from this device to the server, and the end of it.
import { beforeEach, expect, test, vi } from 'vitest';
let models = true;
let read: (f: File) => Promise<string[]> = async () => [];
vi.mock('./here.ts', () => ({ NO_READER: 'no reader', hasModels: async () => models, readHere: (f: File) => read(f) }));
import { looks } from './looks.svelte.ts';

const BILL = ['Sample Kirana', 'Date 14/12/2026', 'Grand Total Rs. 431.50'];
const PAID = [{ id: 't1', date: '2026-12-14', amount: -431.5, name: 'Sample Kirana' }];
const file = (n: string) => new File(['x'], n, { type: 'image/jpeg', lastModified: Date.UTC(2026, 11, 20) });
const ask = (n: string, more = {}) => ({ file: async () => file(n), paid: () => PAID, ...more });
const ends = (id: string) => vi.waitFor(() => expect(['done', 'none']).toContain(looks.at[id]?.state));
beforeEach(() => { looks.clear(); models = true; read = async () => BILL; });

test('one photo after the other, with the shop, the day, the total and the payment that fits', async () => {
	let now = 0, most = 0;
	read = async () => { most = Math.max(most, ++now); await new Promise((r) => setTimeout(r, 5)); now--; return BILL; };
	for (const id of ['a', 'b', 'c']) looks.add(id, ask(id));
	expect(looks.at.c.state).toBe('wait');
	await ends('c');
	expect(most).toBe(1);
	expect(looks.at.a.first).toEqual({ total: 431.5, date: '2026-12-14', shop: 'Sample Kirana', payment: 't1' });
});
test('a failure says why, and the next photo still gets its look', async () => {
	read = async (f) => { if (f.name === 'a') throw new Error('It took too long on this device.'); return f.name === 'b' ? [] : BILL; };
	for (const id of ['a', 'b', 'c']) looks.add(id, ask(id));
	await ends('c');
	expect(looks.at.a).toMatchObject({ state: 'none', why: 'It took too long on this device.' });
	expect(looks.at.b.why).toBe('No text was found in the photo.');
	expect(looks.at.c.state).toBe('done');
});
test('a photo that goes to the server while it is read keeps its look, and nothing is kept here', async () => {
	let go = (_: string[]) => {};
	read = () => new Promise((ok) => (go = ok));
	const keep = vi.fn(async () => {});
	looks.add('wait-1', ask('a', { keep }));
	await vi.waitFor(() => expect(looks.at['wait-1'].state).toBe('read'));
	await Promise.resolve();
	looks.move('wait-1', 'bill-1');
	go(BILL);
	await ends('bill-1');
	expect(looks.at['wait-1']).toBeUndefined();
	expect(looks.at['bill-1'].first?.shop).toBe('Sample Kirana');
	expect(keep).not.toHaveBeenCalled();
});
test('after a log out nothing comes back, also not from a photo that was being read', async () => {
	let go = (_: string[]) => {};
	read = () => new Promise((ok) => (go = ok));
	const keep = vi.fn(async () => {});
	looks.add('a', ask('a', { keep }));
	await vi.waitFor(() => expect(looks.at.a.state).toBe('read'));
	looks.clear();
	go(BILL);
	await new Promise((r) => setTimeout(r, 10));
	expect(looks.at).toEqual({});
	expect(keep).not.toHaveBeenCalled();
	read = async () => BILL;
	looks.add('b', ask('b'));
	await ends('b');
});
test('what was read before is not read again; the reader that comes later gives a new turn', async () => {
	const r = vi.fn(async () => { throw new Error('no reader'); });
	read = r;
	looks.add('kept', ask('a', { lines: async () => JSON.stringify(BILL) }));
	looks.add('later', ask('b'));
	await ends('later');
	expect(looks.at.kept.state).toBe('done');
	expect(r).toHaveBeenCalledTimes(1);
	await looks.check();
	expect(looks.at.later).toBeUndefined();
	expect(looks.at.kept).toBeDefined();
});
