/* eslint-disable @typescript-eslint/no-explicit-any */
// Cases a bug hunt proved wrong once: payments in place, select many. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, tick, unmount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/transactions'), params: {}, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import { api } from '#lib/api.ts';
import { runWrite } from '#lib/p2/writes.ts';
import { setTransport } from '#lib/p2/client.ts';
import RowPanel from '#lib/sections/RowPanel.svelte';
import SelectBar from '#lib/sections/SelectBar.svelte';
import Edit from '#lib/ui/InlineEdit.svelte';

const pay = (id: string, who: string, o: any = {}) => ({ id, date: '2026-12-02', amount: -10, merchant: `UPI ${who}`, counterparty: who, groupKey: `payee:${who}`, category: '', subcategory: '', catSource: 'none', tracked: false, ...o });
const by = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === t || b.getAttribute('aria-label')?.startsWith(t)) as HTMLButtonElement;
const settle = async () => { for (let i = 0; i < 8; i++) await tick(); flushSync(); };
const type = (el: any, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
const out = (el: Element) => el.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
let post: any;
beforeEach(() => {
	vi.restoreAllMocks();
	document.body.innerHTML = '';
	store.endSelect(); store.closeRow(); store.reviewRun = false;
	store.wide = true; store.offline = false; store.want = null; store.infoId = null; store.toasts = [];
	store.clearFilters();
	store.snap = { transactions: [pay('a', 'Shop A'), pay('b', 'Shop B'), pay('c', 'Shop C'), pay('a2', 'Shop A')], trips: [], receipts: [], recurring: [], cards: [], failed: [], receiptCategories: [{ name: 'Groceries', type: 'expense', subcategories: [] }], people: [], groups: [] } as any;
	vi.spyOn(store, 'refresh').mockResolvedValue(undefined as any);
	post = vi.spyOn(api, 'post').mockResolvedValue({ cmd: 'c1' } as any);
});

test('review run: a quick second pick goes on to the third payment, not back to the first', async () => {
	let go: any;
	post.mockImplementationOnce(() => new Promise((r) => (go = r)));
	store.startReview();
	expect(store.openId).toBe('a');
	const one = store.reviewPick(store.transactions[0], 'Groceries', '', true);
	expect(store.openId).toBe('b');
	void store.reviewPick(store.transactions[1], 'Groceries', '', true);
	const at = store.openId;
	go({ cmd: 'c1' }); await one;
	expect(at).toBe('c');
});

test('after a new name, "Make them one" sends the payee that is there now', async () => {
	mount(RowPanel, { target: document.body, props: { get t() { return store.transactions[0]; }, side: true } as any }); flushSync();
	by('Name').click(); await settle();
	let f: any = document.querySelector('h2 input');
	type(f, 'Corner'); f.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); await settle();
	expect(store.transactions[0].groupKey).toBe('payee:Corner');
	by('Name').click(); await settle();
	f = document.querySelector('h2 input'); type(f, 'Shop B'); await settle();
	by('Make them one').click(); await settle();
	expect(post.mock.calls.at(-1)[1].args).toEqual(['merchant-merge', 'payee:Corner', 'payee:Shop B']);
});

test('a note that could not be saved as the next payment opened is not gone', async () => {
	const c = mount(RowPanel, { target: document.body, props: { t: store.transactions[0], side: true } as any }); flushSync();
	by('More').click(); await settle(); by('Note').click(); await settle();
	type(document.querySelector('textarea'), 'for the party');
	store.offline = true; flushSync();
	await unmount(c); await settle();
	const kept = store.toasts.some((t) => t.retry || t.text.includes('for the party'));
	expect(post).not.toHaveBeenCalled();
	expect(kept).toBe(true);
});

test('a field that was opened and left as it is does not write the old text over a newer one', async () => {
	const onsave = vi.fn();
	store.cachedAt = 'old'; // any reactive text
	mount(Edit, { target: document.body, props: { get value() { return store.cachedAt; }, label: 'Note', allowEmpty: true, onsave } as any }); flushSync();
	by('Note').click(); await settle();
	store.cachedAt = 'newer'; flushSync();
	out(document.querySelector('input')!); await settle();
	expect(onsave).not.toHaveBeenCalled();
});

test('a note that starts with two dashes is saved', async () => {
	const seen: any[] = [];
	setTransport(async (_u, i) => { seen.push(JSON.parse(String(i.body))); return new Response('{}'); });
	await runWrite(['txn-note', 'a', '--half is for Asha'], { views: {} as any, snap: store.snap });
	expect(seen[0].args.note).toBe('--half is for Asha');
});

test('a change of many does not touch ticked payments that the filter hides', async () => {
	mount(SelectBar, { target: document.body }); flushSync();
	store.tick('a'); store.tick('b');
	store.setFilterPart('q', 'Shop B'); flushSync();
	expect(store.rows.map((r: any) => r.id)).toEqual(['b']);
	[...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Reviewed')!.click(); await settle();
	expect(post.mock.calls[0][1].args).toEqual(['set-tracked-many', '1', 'b']);
});

test('a ticked payment that is gone does not count', () => {
	mount(SelectBar, { target: document.body }); flushSync();
	store.tick('a'); store.tick('b');
	store.snap = { ...store.snap, transactions: store.snap.transactions.filter((t: any) => t.id !== 'a') }; flushSync();
	expect(document.querySelector('.what')!.textContent).toContain('1 ticked');
});

test('Retry of a note that failed does not go over the note saved after it', async () => {
	post.mockRejectedValueOnce(new Error('x'));
	await store.setNote('a', 'first');
	const retry = store.toasts.at(-1)!.retry!;
	await store.setNote('a', 'second');
	const still = store.toasts.some((t) => t.retry === retry);
	if (still) { retry(); await settle(); }
	expect(store.txnNotes.a).toBe('second');
});
