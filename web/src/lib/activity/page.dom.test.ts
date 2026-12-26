// The Activity page on made-up changes: folding, undo and older pages.
/* eslint-disable */
import { expect, test, vi } from 'vitest';
import { flushSync, mount, tick } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/activity'), params: {}, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import { setTransport } from '#lib/p2/client.ts';
import Page from '../../routes/activity/+page.svelte';
const wait = (n: number) => new Promise((r) => setTimeout(r, n));
const ent = (seq: number, o: any = {}) => ({ cmd_id: 'c' + seq, seq, at: '2026-12-10T06:00:00Z', name: 'transfer.scan', title: 'Looked for transfers', items: [{ txn_id: 't' + seq, name: 'Shop ' + seq, amount: '-₹10.00', date: '2026-12-10', account: 'SBI', changes: [] }], more: 0, undone: false, undone_at: null, is_undo: false, can_undo: true, changed_later: false, source: 'Automatic', ...o });
let asked: string[] = [];
/** Like a browser: it calls back once when it starts to look, then only when in-view CHANGES. The list is short: always in view. */
class IO { cb: any; constructor(cb: any) { this.cb = cb; } observe() { setTimeout(() => this.cb([{ isIntersecting: true }]), 0); } disconnect() {} unobserve() {} }
async function show(all: any[]) {
	document.body.innerHTML = ''; asked = [];
	(globalThis as any).IntersectionObserver = IO;
	store.offline = false; store.snap = { transactions: [], trips: [], receipts: [], recurring: [], cards: [], failed: [], receiptCategories: [], people: [], vehicles: [] } as any;
	setTransport(async (u: any) => {
		const q = new URL(String(u), 'http://x').searchParams; asked.push(q.get('before') ?? 'top');
		const b = Number(q.get('before') ?? Infinity);
		return new Response(JSON.stringify({ entries: all.filter((e) => e.seq < b).slice(0, Number(q.get('limit'))) }), { headers: { 'content-type': 'application/json' } });
	});
	mount(Page, { target: document.body }); await wait(700); flushSync(); await tick();
}
const lines = () => document.querySelectorAll('.log > section > ul > li').length;
test('a page that folds into one line still loads the older ones', async () => {
	await show(Array.from({ length: 300 }, (_, i) => ent(1000 - i)));
	await wait(900); flushSync();
	expect(lines()).toBe(1);
	expect(document.querySelector('.main b')?.textContent).toContain('· 300');
	expect(document.querySelector('.end')?.textContent).toContain('start of your history');
});
test('each change in a folded run has its own undo', async () => {
	await show([ent(9), ent(8)]);
	(document.querySelector('.main') as HTMLElement).click(); await wait(50); flushSync();
	expect([...document.querySelectorAll('.pays button')].filter((x) => x.textContent!.trim() === 'Undo').length).toBe(2);
});
test('an open line stays open when an older page joins its run', async () => {
	const all = Array.from({ length: 80 }, (_, i) => ent(1000 - i));
	let fire: any;
	class IO2 { constructor(cb: any) { fire = cb; } observe() {} disconnect() {} unobserve() {} }
	await show([]); document.body.innerHTML = '';
	(globalThis as any).IntersectionObserver = IO2;
	setTransport(async (u: any) => { const q = new URL(String(u), 'http://x').searchParams; const b = Number(q.get('before') ?? Infinity); return new Response(JSON.stringify({ entries: all.filter((e) => e.seq < b).slice(0, Number(q.get('limit'))) }), { headers: { 'content-type': 'application/json' } }); });
	mount(Page, { target: document.body }); await wait(700); flushSync();
	(document.querySelector('.main') as HTMLElement).click(); await wait(50); flushSync();
	fire([{ isIntersecting: true }]); await wait(300); flushSync();
	expect(document.querySelector('.main b')!.textContent).toContain('· 80');
	expect(document.querySelector('.main')!.getAttribute('aria-expanded')).toBe('true');
});

test('a busy server: the page asks again by itself, and a new filter stops the old question', async () => {
	await show([ent(9)]); document.body.innerHTML = '';
	let n = 0;
	setTransport(async () => { if (++n === 1) throw new DOMException('slow', 'TimeoutError'); return new Response(JSON.stringify({ entries: [ent(9)] }), { headers: { 'content-type': 'application/json' } }); });
	mount(Page, { target: document.body }); await wait(300); flushSync();
	expect(document.body.textContent).toContain('Trying again');
	expect(document.body.textContent).not.toContain('did not load');
	await wait(1700); flushSync();
	expect(n).toBe(2);
	expect(lines()).toBe(1);
});

test('a filter that fails once: no older page joins the rows of the filter before it', async () => {
	await show([ent(9)]); document.body.innerHTML = ''; asked = [];
	let n = 0;
	const all = Array.from({ length: 120 }, (_, i) => ent(1000 - i));
	setTransport(async (u: any) => {
		const q = new URL(String(u), 'http://x').searchParams; const b = q.get('before'); asked.push(b ?? 'top');
		if (b && ++n === 1) throw new DOMException('slow', 'TimeoutError');
		return new Response(JSON.stringify({ entries: all.filter((e) => e.seq < Number(b ?? Infinity)).slice(0, 50) }), { headers: { 'content-type': 'application/json' } });
	});
	mount(Page, { target: document.body }); await wait(900); flushSync();
	expect(asked, 'a busy server gets time before the next question').toEqual(['top', '951']);
	expect(document.querySelector('.log')!.getAttribute('aria-busy')).toBe('true');
	await wait(1500); flushSync();
	expect(asked.slice(0, 3)).toEqual(['top', '951', '951']);
});
