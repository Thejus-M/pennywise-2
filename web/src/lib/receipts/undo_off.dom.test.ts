/* eslint-disable */
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount, tick } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/'), params: {}, status: 200, state: {} } }));
import BillBoard from './BillBoard.svelte';
import Host from './BoardHost.test.svelte';
import { splits } from '#lib/read/splits.svelte.ts';
import { store } from '#lib/store.svelte.ts';
const items = [{ line: 1, description: 'Rice', amount: 100, category: 'Food', subcategory: '' }, { line: 2, description: 'Soap', amount: 200, category: 'Home', subcategory: '' }];
const receipt = (o: any = {}) => ({ id: 'b', state: 'unmatched', readState: 'read', transactionId: null, merchant: 'Demo Mart', date: '2026-12-02', total: 300, items, details: {}, fees: [], taxes: [], ...o });
let c: any;
beforeEach(() => { if (c) void unmount(c); c = null; document.body.innerHTML = ''; localStorage.clear(); });
const txt = () => document.querySelector('.savebar')?.textContent?.replace(/\s+/g, ' ') ?? 'NO BAR';
test('held split: categories of the reading stay', async () => {
	const held = { shop: 'Demo Mart', date: '', total: 300, lines: items.map(({ line, description, amount }) => ({ line, description, amount })), draft: { people: ['Asha'], overrides: {}, items: [{ line: 1, people: ['You'], mode: 'even', values: {} }, { line: 2, people: ['You', 'Asha'], mode: 'even', values: {} }] } };
	const sent: any[] = [];
	vi.spyOn(store, 'assignReceipt').mockImplementation(async (id: any, p: any) => (sent.push(p), null as any));
	vi.spyOn(store, 'receipts', 'get').mockReturnValue([receipt({ state: 'linked', transactionId: 't' })] as any);
	splits.at = { b: held as any };
	const { default: H } = await import('./HeldSplits.svelte');
	c = mount(H, { target: document.body }); flushSync(); await tick();
	expect(sent[0]?.map((p: any) => p.category)).toEqual(['Food', 'Home']);
});
test('undo after the last person is off gives the same split back', async () => {
	const toasts: any[] = []; vi.spyOn(store, 'toast').mockImplementation(((...a: any[]) => toasts.push(a)) as any);
	c = mount(Host, { target: document.body, props: { C: BillBoard, receipt: receipt({ assignPending: true, assign: { 1: { category: 'Food', subcategory: '', people: [], me: true }, 2: { category: 'Home', subcategory: '', people: ['Asha'], me: false } } }), txn: null } }); flushSync();
	const who = () => document.querySelector('.slip')!.textContent!.replace(/\s+/g, ' ');
	const was = who();
	const btn = (re: RegExp) => [...document.querySelectorAll<HTMLButtonElement>('button')].find((b) => re.test(b.textContent! + (b.getAttribute('aria-label') ?? '')));
	btn(/\+ Add/)!.click(); flushSync();
	[...document.querySelectorAll<HTMLElement>('.prow')].find((e) => /Asha/.test(e.textContent!))!.querySelector('input')!.click(); flushSync();
	const undo = toasts.find((t) => typeof t[4] === 'function'); undo[4](); flushSync();
	expect(who()).toBe(was);
});
