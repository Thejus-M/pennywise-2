// Select many: a tick, a range, one change with one Undo, and no ticks that stay behind. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, tick } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/transactions'), params: {}, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import SelectBar from './SelectBar.svelte';
import TxnRow from './TxnRow.svelte';
const pay = (id: string, o: any = {}) => ({ id, date: '2026-12-02', amount: -10, merchant: 'A', counterparty: 'A', groupKey: 'payee:A', category: '', subcategory: '', tracked: false, last4: '1234', bank: 'SBI', currency: 'INR', ...o });
const key = (k: string, o: any = {}, el: Element = document.body) => { el.dispatchEvent(new KeyboardEvent('keydown', { key: k, bubbles: true, cancelable: true, ...o })); flushSync(); };
let w: any;
beforeEach(() => {
	document.body.innerHTML = '';
	store.endSelect(); store.closeRow(); store.wide = true; store.offline = false; store.toasts = [];
	store.snap = { transactions: ['a', 'b', 'c', 'd'].map((i) => pay(i)), trips: [], receipts: [], recurring: [], cards: [], failed: [], receiptCategories: [], people: [] } as any;
	w = vi.spyOn(store, 'write').mockResolvedValue({ cmd: 'c9' }); w.mockClear();
});
test('X ticks and closes the open payment; Shift takes all between; Esc ends it', () => {
	mount(TxnRow, { target: document.body, props: { t: store.transactions[0] } as any }); mount(SelectBar, { target: document.body }); flushSync();
	store.openId = 'a';
	key('x', {}, document.querySelector('[data-row]')!);
	expect([store.selectionMode, store.openId, store.selectedIds]).toEqual([true, null, ['a']]);
	store.tick('c', true); flushSync();
	expect(store.selectedIds).toHaveLength(3);
	expect(document.querySelector('.what')!.textContent).toContain('3 ticked');
	key('a', { ctrlKey: true });
	expect(store.selectedIds).toHaveLength(4);
	key('Escape');
	expect([store.selectionMode, store.selectedIds]).toEqual([false, []]);
});
test('one command for all, one Undo; the ticks stay when it was not saved', async () => {
	store.tick('a'); store.tick('b');
	w.mockResolvedValueOnce(null);
	await store.reviewMany(store.selectedIds, true);
	expect(store.selectedIds).toHaveLength(2);
	await store.categoriseMany(store.selectedIds, 'Groceries', '');
	expect(w.mock.calls.at(-1)[0]).toEqual(['txn-category-many', 'Groceries', '', 'a', 'b']);
	expect([store.selectionMode, store.selectedIds]).toEqual([true, []]);
	expect(store.toasts.at(-1)!.text).toBe('2 payments are now Groceries.');
	store.toasts.at(-1)!.undo!(); await tick();
	expect(w.mock.calls.at(-1)[0]).toEqual(['undo', 'c9']);
});
test('a hold on a touch screen ticks; the click that ends it does not open or untick', () => {
	vi.useFakeTimers();
	store.wide = false;
	mount(TxnRow, { target: document.body, props: { t: store.transactions[0] } as any }); flushSync();
	const row = document.querySelector<HTMLElement>('[data-row]')!;
	const down = new Event('pointerdown', { bubbles: true }) as any; Object.assign(down, { pointerType: 'touch', clientX: 1, clientY: 1 });
	row.dispatchEvent(down); vi.advanceTimersByTime(500); row.click(); flushSync();
	expect([store.selectedIds, store.openId]).toEqual([['a'], null]);
	row.click(); flushSync();
	expect(store.selectedIds).toEqual([]);
	vi.useRealTimers();
});
test('a payment that the filter hides is shown: the filter goes, with Undo', () => {
	store.setFilterPart('q', 'nothing like it'); flushSync();
	store.tick('a');
	store.showTransaction('b');
	expect([store.openId, store.jumpId, store.selectionMode, store.filter.q]).toEqual(['b', 'b', false, '']);
	expect(store.toasts.at(-1)!.text).toContain('filters are cleared');
	store.toasts.at(-1)!.undo!();
	expect(store.filter.q).toBe('nothing like it');
	store.clearFilters();
});
