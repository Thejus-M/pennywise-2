// The open payment on a phone: the note, then the bill; "More" has the rest. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, tick } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/transactions'), params: {}, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import RowPanel from './RowPanel.svelte';
import TxnRow from './TxnRow.svelte';

const SBI = (remark: string) => `UPI- TRANSFER TO 40123456789 UPI/DR/412345678901/DEMO SHOP/SBIN/demo@ybl/${remark}`;
const pay = (id: string, remark: string, o: any = {}) => ({ id, bank: 'SBI', date: '2026-12-02', amount: -90, merchant: SBI(remark), counterparty: 'Demo Shop', groupKey: 'payee:Demo Shop', category: 'Food Out', subcategory: '', catSource: 'payee', tracked: true, ...o });
const bill = { id: 'r1', transactionId: 'a', state: 'linked', readState: 'read', merchant: 'Demo Shop', total: 90, printedTotal: 90, items: [{ line: 0, description: 'Masala dosa', amount: 90, qty: 1 }], fees: [], pages: [] };
const btn = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === t || b.getAttribute('aria-label')?.startsWith(t)) as HTMLButtonElement;
const settle = async () => { for (let i = 0; i < 8; i++) await tick(); flushSync(); };
const type = (el: any, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
let w: any;
beforeEach(() => {
	document.body.innerHTML = '';
	Element.prototype.animate ??= (() => ({ cancel() {}, finished: Promise.resolve(), onfinish: null })) as any;
	store.wide = false; store.offline = false; store.want = null; store.infoId = null; store.openId = null; store.reviewRun = false; store.toasts = [];
	store.snap = { transactions: [pay('a', 'BIRTHDAY LUNCH'), pay('b', 'BIRTHDAY LUNCH'), pay('c', 'NO REMARK')], trips: [], receipts: [bill], recurring: [], cards: [], failed: [], receiptCategories: [{ name: 'Food Out', type: 'expense', subcategories: [] }], people: [], txnNotes: {} } as any;
	w = vi.spyOn(store, 'write').mockResolvedValue({ cmd: 'c1', payments: 1 });
	w.mockClear();
});
const open = (i: number) => { mount(RowPanel, { target: document.body, props: { t: store.transactions[i] } as any }); flushSync(); };

test('with a bill: the remark as the note, then the bill; nothing to edit until More', () => {
	open(0);
	const note = document.querySelector('.note')!, paper = document.querySelector('.paperside')!;
	expect(note.textContent).toContain('BIRTHDAY LUNCH');
	expect(paper.textContent).toContain('Masala dosa');
	expect(note.compareDocumentPosition(paper) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
	expect(document.querySelector('.incat')!.textContent).toContain('Food Out');
	expect(document.querySelector('dl.facts')).toBeNull();
	btn('More').click(); flushSync();
	expect(document.querySelector('dl.facts')).not.toBeNull();
	expect(btn('Unlink the bill')).toBeTruthy();
});
test('without a bill the details stand there at once, under the note', () => {
	open(1);
	expect(document.querySelector('dl.facts')).not.toBeNull();
	expect(document.querySelector('.morebtn')).toBeNull();
	expect(btn('Link a bill')).toBeTruthy();
	expect(document.querySelector('.note')!.textContent).toContain('BIRTHDAY LUNCH');
});
test('a remark is only shown as the note: opening, leaving or clearing it saves nothing', async () => {
	open(0);
	btn('Note').click(); await settle();
	const f = document.querySelector('textarea')!;
	expect(f.value).toBe('BIRTHDAY LUNCH');
	f.dispatchEvent(new FocusEvent('focusout', { bubbles: true })); await settle();
	btn('Note').click(); await settle();
	type(document.querySelector('textarea'), '');
	document.querySelector('textarea')!.dispatchEvent(new FocusEvent('focusout', { bubbles: true })); await settle();
	expect(w).not.toHaveBeenCalled();
	expect(document.querySelector('.note')!.textContent).toContain('BIRTHDAY LUNCH');
});
test('a note of the user stands before the remark, and cleared it gives the remark back', async () => {
	store.snap = { ...store.snap, txnNotes: { a: 'For Asha' } } as any;
	open(0);
	expect(document.querySelector('.note')!.textContent).toContain('For Asha');
	btn('Note').click(); await settle();
	type(document.querySelector('textarea'), '');
	document.querySelector('textarea')!.dispatchEvent(new FocusEvent('focusout', { bubbles: true })); await settle();
	expect(w.mock.calls.map((x: any) => x[0])).toEqual([['txn-note', 'a', '']]);
});
test('the swipe to Category opens More and the picker', async () => {
	open(0);
	store.edit('a', 'category'); flushSync(); await settle();
	expect(document.querySelector('dl.facts')).not.toBeNull();
	expect(document.querySelector('[role=dialog]')).not.toBeNull();
});
test('closing More saves a name that was typed', async () => {
	open(0);
	btn('More').click(); await settle();
	btn('Name').click(); await settle();
	type(document.querySelector('dl.facts input'), 'Corner Shop');
	btn('Less').click(); await settle();
	await vi.waitFor(() => expect(w.mock.calls[0]?.[0]).toEqual(['rename', 'a', 'Corner Shop']));
});
test('the mark in the row: note, bill, both, or none', () => {
	store.snap = { ...store.snap, receipts: [bill, { ...bill, id: 'r2', transactionId: 'c' }] } as any;
	const seen = [0, 1, 2].map((i) => {
		document.body.innerHTML = '';
		mount(TxnRow, { target: document.body, props: { t: store.transactions[i] } as any }); flushSync();
		return document.querySelector('[data-mark]')?.getAttribute('data-mark') ?? '';
	});
	expect(seen).toEqual(['both', 'note', 'bill']);
});
