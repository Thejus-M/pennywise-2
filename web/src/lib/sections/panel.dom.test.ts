// The open payment: what is typed is saved, to the payment it was typed for. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/transactions'), params: {}, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import RowPanel from './RowPanel.svelte';
import CategoryPicker from './CategoryPicker.svelte';

const pay = (id: string, who: string, o: any = {}) => ({ id, date: '2026-12-02', amount: -10, merchant: `UPI ${who}`, counterparty: who, groupKey: `payee:${who}`, category: '', subcategory: '', catSource: 'none', ...o });
const cats = [{ name: 'Food Out', type: 'expense', subcategories: ['Delivery'] }, { name: 'Groceries', type: 'expense', subcategories: [] }, { name: 'Salary', type: 'income', subcategories: [] }];
const by = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === t || b.getAttribute('aria-label')?.startsWith(t)) as HTMLButtonElement;
const settle = async () => { for (let i = 0; i < 6; i++) await tick(); flushSync(); };
const type = (el: HTMLInputElement | HTMLTextAreaElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
let w: any;
beforeEach(() => {
	document.body.innerHTML = '';
	store.wide = true; store.offline = false; store.want = null; store.infoId = null; store.toasts = [];
	store.snap = { transactions: [pay('a', 'Shop A'), pay('b', 'Shop B'), pay('a2', 'Shop A')], trips: [], receipts: [], recurring: [], cards: [], failed: [], receiptCategories: cats, people: [] } as any;
	w = vi.spyOn(store, 'write').mockResolvedValue({ cmd: 'c1', payments: 2 });
	w.mockClear();
});
const open = (i = 0) => { const c = mount(RowPanel, { target: document.body, props: { t: store.transactions[i], side: true } as any }); flushSync(); return c; };

test('a note that was typed goes to its own payment when the next one opens', async () => {
	const c = open();
	by('More').click(); await settle(); by('Note').click(); await settle();
	type(document.querySelector('textarea')!, 'for the party');
	await unmount(c); await settle();
	expect(w.mock.calls.map((x: any) => x[0])).toEqual([['txn-note', 'a', 'for the party']]);
	store.toasts.at(-1)!.undo!(); await settle();
	expect(w.mock.calls.at(-1)[0]).toEqual(['undo', 'c1']);
});
test('F2 puts the focus in the name; Enter saves it for the payee, Esc does not', async () => {
	store.want = { id: 'a', what: 'name' };
	open(); await settle();
	const f = document.querySelector<HTMLInputElement>('h2 input')!;
	expect(document.activeElement).toBe(f);
	expect(store.want).toBeNull();
	type(f, 'Corner shop');
	f.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); await settle();
	expect(w.mock.calls[0][0]).toEqual(['rename', 'a', 'Corner shop']);
	expect(store.toasts.at(-1)!.text).toContain('2 payments');
	by('Name').click(); await settle();
	type(document.querySelector('h2 input')!, 'Other');
	document.querySelector('h2 input')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); await settle();
	expect(w).toHaveBeenCalledTimes(1);
});
test('the name of another payee asks first and is never saved by leaving', async () => {
	const c = open();
	by('Name').click(); await settle();
	const f = document.querySelector<HTMLInputElement>('h2 input')!;
	type(f, 'shop b');
	f.dispatchEvent(new FocusEvent('focusout', { bubbles: true })); await settle();
	expect(w).not.toHaveBeenCalled();
	by('Make them one').click(); await settle();
	expect(w.mock.calls[0][0]).toEqual(['merchant-merge', 'payee:Shop A', 'payee:Shop B']);
	by('Name').click(); await settle();
	type(document.querySelector('h2 input')!, 'Shop B');
	await unmount(c); await settle();
	expect(w).toHaveBeenCalledTimes(1);
	expect(store.toasts.at(-1)!.text).toContain('Not renamed');
});
test('a save that fails keeps the text in the field', async () => {
	w.mockResolvedValue(null);
	open();
	by('More').click(); await settle(); by('Note').click(); await settle();
	const f = document.querySelector('textarea')!;
	type(f, 'keep me');
	f.dispatchEvent(new FocusEvent('focusout', { bubbles: true })); await settle();
	expect(document.querySelector('textarea')!.value).toBe('keep me');
	expect(document.querySelector('[role=alert]')!.textContent).toContain('Not saved');
});
test('the picker by keyboard: type, Enter; a number takes a likely one; Esc steps back', async () => {
	const onpick = vi.fn(), onclose = vi.fn();
	store.snap = { ...store.snap, transactions: [pay('a', 'Shop A'), pay('a2', 'Shop A', { category: 'Groceries' })] } as any;
	mount(CategoryPicker, { target: document.body, props: { amount: -10, txn: store.transactions[0], focus: 'field', scope: true, onpick, onclose } as any }); flushSync(); await settle();
	const f = document.querySelector<HTMLInputElement>('.find input')!;
	expect(document.activeElement).toBe(f);
	const press = (key: string) => { f.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true })); flushSync(); };
	press('1');
	expect(onpick).toHaveBeenLastCalledWith('Groceries', '');
	type(f, 'deli'); press('Enter');
	expect(onpick).toHaveBeenLastCalledWith('Food Out', 'Delivery');
	press('Escape'); expect(f.value).toBe(''); expect(onclose).not.toHaveBeenCalled();
	press('Escape'); expect(onclose).toHaveBeenCalled();
	expect(document.body.textContent).toContain('All 2 from Shop A');
});
test('a pick for all changes only the payments that follow the payee', () => {
	w.mockRestore();
	store.snap = { ...store.snap, transactions: [pay('a', 'Shop A'), pay('own', 'Shop A', { category: 'Salary', catSource: 'txn' }), pay('c', 'Shop A', { catSource: 'rule', category: 'Food Out' })] } as any;
	const seen = vi.spyOn(store, 'write').mockImplementation(async (_a, patch) => { store.snap = patch!(store.snap); return null; });
	void store.setCategory(store.transactions[0], 'Groceries', '', false);
	expect(store.transactions.map((t: any) => t.category)).toEqual(['Groceries', 'Salary', 'Groceries']);
	seen.mockRestore();
});

test('one side of a transfer can still get a note, and nothing that does not fit it', async () => {
	store.snap.transactions[0] = pay('a', 'Me', { transferId: 'a>b' });
	open(); await settle();
	by('More actions').click(); await settle();
	expect(by('Add a note')).toBeTruthy();
	expect(by('It comes back regularly')).toBeUndefined();
	by('Add a note').click(); await settle();
	expect(document.querySelector('textarea')).toBeTruthy();
});
test('a movie ticket looks like a ticket on a laptop too; its menu gives the table', async () => {
	store.snap = { ...store.snap, transactions: [pay('m', 'Cinema')], receipts: [{ id: 'r1', state: 'linked', transactionId: 'm', kind: 'movie', merchant: 'Demo Cinemas', date: '2026-12-02', total: 10, readState: 'read', items: [{ name: 'Ticket', amount: 10, qty: 1, line: 0 }], details: { kind: 'movie', movie: 'The Demo Film', seats: 'A1' } }] } as any;
	open(); await settle();
	expect(document.body.textContent).toContain('Movie ticket');
	expect(document.querySelector('table')).toBeNull();
	by('More about the bill').click(); await settle(); by('Show as a table').click(); await settle();
	by('More about the bill').click(); await settle();
	expect(by('Show as a ticket')).toBeTruthy();
});
test('a payment the AI found no clue for asks for a pick, and the pick opens', async () => {
	store.snap = { ...store.snap, transactions: [pay('a', 'Shop A', { noClue: true }), pay('b', 'Shop B', { noClue: true, category: 'Groceries' })] } as any;
	const c = open();
	by('No clue: pick one').click(); await settle(); await settle();
	expect(store.want).toBeNull();
	expect(document.querySelector('.edit')).toBeTruthy();
	await unmount(c); await settle();
	open(1);
	expect(by('No clue: pick one')).toBeUndefined();
});
