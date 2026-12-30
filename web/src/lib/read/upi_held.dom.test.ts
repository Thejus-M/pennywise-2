/* eslint-disable */
import 'fake-indexeddb/auto';
import { expect, test, vi } from 'vitest';
import { flushSync, mount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
const P = vi.hoisted(() => ({ page: { url: new URL('http://x/'), params: { id: 'b' } as any, status: 200, state: {} } }));
vi.mock('$app/state', () => P);
import { store } from '#lib/store.svelte.ts';
import { splits } from './splits.svelte.ts';
import HeldSplits from '#lib/receipts/HeldSplits.svelte';
import Page from '../../routes/split/photo/[id]/+page.svelte';
const lines = [{ line: 1, description: 'Rice', amount: 100 }, { line: 2, description: 'Soap', amount: 200 }];
const held: any = { shop: 'Demo Mart', date: '2026-12-02', total: 300, lines, draft: { people: ['Asha'], overrides: {}, items: [{ line: 1, people: ['You'], mode: 'even', values: {} }, { line: 2, people: ['Asha'], mode: 'even', values: {} }] } };
test('a held split whose bill went away can be removed', () => {
	splits.at = { gone: held };
	const c = mount(HeldSplits, { target: document.body, props: { list: true } }); flushSync();
	expect(document.body.textContent!.replace(/\s+/g, ' ') + ' | ' + [...document.querySelectorAll('button,a')].map((b) => b.textContent!.trim())).toMatch(/Remove|Delete/);
});
test('the page opened before the held splits are read shows them after', () => {
	document.body.innerHTML = ''; splits.at = {};
	vi.spyOn(store, 'receipts', 'get').mockReturnValue([{ id: 'b', merchant: 'Demo Mart', date: '2026-12-02', total: 300, scanning: false, items: lines, taxes: [] }] as any);
	mount(Page, { target: document.body }); flushSync();
	splits.at = { b: held }; flushSync();
	expect(document.querySelector('.items')!.textContent).toMatch(/Asha/);
});

const upi = { id: 'b', kind: 'upi', state: 'unmatched', merchant: 'Demo Mart', date: '2026-12-02', total: 300, scanning: false, items: [], taxes: [], assign: {}, assignWhole: null };
const heldUpi: any = { shop: 'Demo Mart', date: '2026-12-02', total: 300, lines: [{ line: 1, description: 'Whole payment', amount: 300 }], draft: { people: ['Asha'], overrides: {}, items: [{ line: 1, people: [], mode: 'even', values: {} }], whole: { mode: 'percent', values: { Asha: 25 } } } };
test('UPI split saved offline: shows again', () => {
	document.body.innerHTML = ''; splits.at = { b: heldUpi };
	vi.spyOn(store, 'receipts', 'get').mockReturnValue([upi] as any);
	mount(Page, { target: document.body }); flushSync();
	expect(document.querySelector('.people')!.textContent).toMatch(/Asha/);
});
test('UPI split saved offline: goes to the bill', async () => {
	document.body.innerHTML = ''; splits.at = { b: heldUpi };
	const s = vi.spyOn(store, 'assignReceipt').mockResolvedValue(null as any);
	mount(HeldSplits, { target: document.body }); flushSync(); await Promise.resolve();
	expect(s).toHaveBeenCalled();
});
