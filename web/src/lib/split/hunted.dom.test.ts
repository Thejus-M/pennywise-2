/* eslint-disable @typescript-eslint/no-explicit-any */
// Cases a bug hunt proved wrong once: the split page and its maths. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
const nav = vi.hoisted(() => ({ before: [] as any[], goto: vi.fn() }));
vi.mock('$app/navigation', () => ({ goto: nav.goto, beforeNavigate: (f: any) => nav.before.push(f), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/split/a'), params: { id: 'a' }, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import * as S from './state.ts';
import { join, start as begin } from './test_help.ts';
import { shareModel, shareText } from './share.ts';
import Split from '../../routes/split/[id]/+page.svelte';
const btn = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === t) as HTMLButtonElement;
let c: any, w: any;
const start = (o: any = {}) => {
	store.snap = { transactions: [{ id: 'a', date: '2026-12-02', amount: -300, merchant: 'Shop', counterparty: 'Shop', groupKey: 'payee:Shop', category: '', ...o }], trips: [], receipts: [], recurring: [], cards: [], failed: [], people: [], groups: [] } as any;
	c = mount(Split, { target: document.body }); flushSync();
};
const add = (n: string) => {
	(document.querySelector('[aria-label="Add or remove people"]') as HTMLElement).click(); flushSync();
	const f = document.querySelector('[aria-label="Search people"]') as HTMLInputElement;
	f.value = n; f.dispatchEvent(new Event('input', { bubbles: true })); flushSync();
	f.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); flushSync();
	btn('Done').click(); flushSync();
};
beforeEach(() => { if (c) void unmount(c); document.body.innerHTML = ''; store.wide = true; store.offline = false; store.navigated = false; store.toasts = []; w = vi.spyOn(store, 'write').mockResolvedValue({ cmd: 'c1' }); w.mockClear(); });

test('a bill that arrives while the split is typed does not change who pays what in silence', () => {
	start(); add('Asha');
	const before = document.querySelector('.sum-list')!.textContent;
	store.snap = { ...store.snap, receipts: [{ id: 'r', state: 'linked', transactionId: 'a', total: 300, items: [{ line: 1, description: 'Tea', amount: 100 }, { line: 2, description: 'Rice', amount: 200 }] }] } as any; flushSync();
	const save = btn('Save split');
	if (!save.disabled) { save.click(); expect(w.mock.calls[0][0].slice(0, 3)).toEqual(['txn-split', 'a', 'Asha=150']); }
	expect(document.querySelector('.sum-list')!.textContent).toBe(before);
});
test('50% and 50% of an odd amount without me can be saved', () => {
	const lines = S.billLines(null, 100.01);
	let d = join(join(begin(null, lines), 'Asha'), 'Ravi');
	d = S.setWhole(d, { mode: 'percent', values: { Asha: 50, Ravi: 50 } });
	expect(S.splitState(d, lines, 100.01).problem).toBeNull();
});
test('a discount, and me on a line with 0 rupees: it adds up and can be saved', () => {
	const lines: any = [{ line: 1, description: 'Dinner', amount: 100 }];
	let d = join(begin(null, lines), 'Asha');
	d = S.setValue(S.setValue(S.setMode(d, 1, 100, 'amount'), 1, 'You', 0), 1, 'Asha', 100);
	expect(S.splitState(d, lines, 90).problem).toBeNull();
});
test('an old split saved with 33% each can still be changed', () => {
	const lines: any = [{ line: 1, description: 'Dinner', amount: 300 }];
	const d = S.load({ paid: 300, people: [{ person: 'Asha', share: 100 }, { person: 'Ravi', share: 100 }], detail: { people: ['Asha', 'Ravi'], overrides: {}, items: [{ line: 1, people: ['You', 'Asha', 'Ravi'], mode: 'percent', values: { You: 33, Asha: 33, Ravi: 33 } }] } }, lines);
	expect(S.savePayload(d, lines, 300)).not.toBeNull();
});
test('Undo of "every line" keeps what was changed after it', () => {
	start(); add('Asha');
	(document.querySelector('[aria-label="More"], [aria-label^="More"]') as HTMLElement)?.click(); flushSync();
	const it = [...document.querySelectorAll('[role=menuitem], button')].find((b) => b.textContent?.includes('Make every line mine')) as HTMLElement;
	it.click(); flushSync();
	const undo = store.toasts.at(-1)!.undo!;
	add('Ravi');
	expect(document.body.textContent).toContain('Ravi');
	undo(); flushSync();
	expect([...document.querySelectorAll('.person')].map((p) => p.textContent).join()).toContain('Ravi');
});
test('three shares of a shared text add up to the line and to the bill', () => {
	for (const paid of [100, 100.01, 99.99, 1234.57]) {
		const r = { items: [{ line: 1, description: 'A', amount: r2(paid * 0.6) }, { line: 2, description: 'B', amount: r2(paid * 0.3) }], discount: 0, taxes: [{ cgst: 1.11, sgst: 1.11, rate: 5 }] };
		let d = join(join(begin(null, S.billLines(r, paid)), 'Asha K'), 'Ravi');
		for (const ex of ['equal', 'percent'] as const) {
			d = S.setExtras(d, ex);
			const st = S.splitState(d, S.billLines(r, paid), paid);
			const m = shareModel('Cafe', '2 Dec', { paid, myShare: st.res.mine, people: d.people.map((p) => ({ person: p, share: st.res.shares[p] })), detail: d }, r);
			for (const p of d.people) {
				const t = shareText(m, p);
				const rows = t.split('\n').filter((l) => l.startsWith('•')).map((l) => Number(/: (-?)₹([\d,.]+)/.exec(l)!.slice(1).join('').replace(/,/g, '')));
				const total = Number(/Total: ₹([\d,.]+)/.exec(t)![1].replace(/,/g, ''));
				expect([paid, ex, p, r2(rows.reduce((a, b) => a + b, 0))]).toEqual([paid, ex, p, total]);
			}
			expect(r2(m.people.reduce((a, p) => a + p.total, 0))).toBe(paid);
		}
	}
});
const r2 = (n: number) => Math.round(n * 100) / 100;
