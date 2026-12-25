/* eslint-disable @typescript-eslint/no-explicit-any */
// A category picked on an item of a split bill is saved, and only that. Made-up data only.
import { expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/'), params: {}, status: 200, state: {} } }));
import BillPaper from './BillPaper.svelte';
import { store } from '#lib/store.svelte.ts';

const items = [{ line: 1, description: 'Eggs', amount: 100 }, { line: 2, description: 'Drinks', amount: 200 }];
const receipt = { id: 'b', state: 'linked', readState: 'read', transactionId: 't', merchant: 'Demo', date: '2026-12-02', total: 300, items, fees: [], taxes: [], assign: { 2: { category: 'Fun', subcategory: '', people: ['Asha'], me: true } } };
const detail = { people: ['Asha'], overrides: {}, clubs: [], items: [1, 2].map((line) => ({ line, people: ['You', 'Asha'], mode: 'even', values: {} })) };
const txn = { id: 't', date: '2026-12-02', amount: -300, category: 'Food', subcategory: '', categoryParts: [{ category: 'Fun', subcategory: '', amount: -100 }, { category: 'Food', subcategory: '', amount: -50 }], split: { paid: 300, myShare: 150, owed: 150, people: [{ person: 'Asha', share: 150, settled: false }], detail } };

test('the icon opens the list on the short paper of a split payment too', () => {
	store.snap = { transactions: [], trips: [], receipts: [], recurring: [], cards: [], failed: [], receiptCategories: ['Fun', 'Food'].map((name) => ({ name, type: 'expense', subcategories: [] })) } as any;
	const split = vi.fn(), w = vi.spyOn(store, 'splitCategories').mockResolvedValue(true), old = vi.spyOn(store, 'assignReceipt').mockResolvedValue(true as any);
	const c = mount(BillPaper, { target: document.body, props: { receipt, txn, compact: true, onsplit: split } });
	flushSync();
	const icons = [...document.querySelectorAll<HTMLButtonElement>('button.pic')];
	expect(icons.map((b) => b.getAttribute('aria-label'))).toEqual(['Category of Eggs: Food. Change', 'Category of Drinks: Fun. Change']);
	icons[0].click();
	flushSync();
	expect(split).not.toHaveBeenCalled();
	const fun = [...document.querySelectorAll<HTMLElement>('.pick button')].find((b) => b.textContent!.trim() === 'Fun')!;
	fun.click();
	flushSync();
	expect(old).not.toHaveBeenCalled();
	expect(w).toHaveBeenCalledWith('t', 'b', [
		{ line: 1, category: 'Fun', subcategory: '', people: ['Asha'], me: true, mine: 50 },
		{ line: 2, category: 'Fun', subcategory: '', people: ['Asha'], me: true, mine: 100 }
	]);
	void unmount(c);
});
