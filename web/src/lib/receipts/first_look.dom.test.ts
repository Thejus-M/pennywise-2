// The first look with the server on: it starts at the upload, shows in the list and in the bill, and goes when the server has read it.
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, expect, test, vi } from 'vitest';
let here = false;
vi.mock('#lib/read/here.ts', async (orig) => ({ ...(await orig<object>()), hasModels: async () => true, readHere: async () => ['Sample Kirana', 'Date 14/12/2026', 'Grand Total Rs. 431.50'] }));
vi.mock('#lib/p2/bridge.ts', async (orig) => ({ ...(await orig<object>()), billLive: async () => null, uploadBill: async () => ({ file: 'b1', scanning: true, here }) }));
import { store } from '#lib/store.svelte.ts';
import { looks } from '#lib/read/looks.svelte.ts';
import ReceiptRow from './ReceiptRow.svelte';
import ReadStatus from './ReadStatus.svelte';

const made: any[] = [];
afterEach(() => { made.splice(0).forEach((m) => void unmount(m)); looks.clear(); looks.on = here = false; });
const text = () => document.body.textContent!.replace(/\s+/g, ' ');
const photo = () => new File(['x'], 'IMG.jpg', { type: 'image/jpeg', lastModified: Date.UTC(2026, 11, 20) });
const receipt = { id: 'b1', scanning: true, readState: 'reading', state: 'unmatched', items: [], storedPath: 'x' };
const snap = () => { store.snap = { receipts: [receipt], transactions: [{ id: 't1', date: '2026-12-14', amount: -431.5, merchant: 'Sample Kirana', rawMerchant: 'Sample Kirana' }], accounts: [] } as any; };

test('a new photo gets its first look at once, and its payment can be linked', async () => {
	snap();
	looks.on = true;
	await store.uploadReceipt(photo());
	await vi.waitFor(() => expect(looks.at.b1?.state).toBe('done'));
	made.push(mount(ReceiptRow, { target: document.body, props: { r: receipt, txn: null, wide: false, open: false, onopen: () => {} } }));
	flushSync();
	expect(text()).toContain('₹431.50');
	expect(text()).toContain('first look');
	const link = vi.spyOn(store, 'linkReceipt').mockImplementation((() => Promise.resolve(true)) as any);
	made.push(mount(ReadStatus, { target: document.body, props: { id: 'b1' } }));
	flushSync();
	expect(text()).toContain('first look, not checked');
	expect(text()).toContain('Fits this payment');
	expect(link).not.toHaveBeenCalled(); // the user links it, not the device
	[...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Link')!.click();
	expect(link).toHaveBeenCalledWith('b1', 't1');
});
test('no look with the switch off, or for a photo that is here already', async () => {
	snap();
	await store.uploadReceipt(photo());
	expect(looks.at).toEqual({});
	[looks.on, here] = [true, true];
	await store.uploadReceipt(photo());
	expect(looks.at).toEqual({});
});
