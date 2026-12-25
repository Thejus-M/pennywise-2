/* eslint-disable @typescript-eslint/no-explicit-any */
// The month bar as in Cashew: older months left, the coming one right, one tap shows a month. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, tick } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/transactions'), params: {}, status: 200, state: {} } }));
import { store, M } from '#lib/store.svelte.ts';
import MonthBar from './MonthBar.svelte';
const now = store.today.slice(0, 7);
const months = () => [...document.querySelectorAll('.months button')].map((b) => b.getAttribute('data-m'));
beforeEach(() => {
	document.body.innerHTML = '';
	const row = (id: string, m: string) => ({ id, date: `${m}-01`, amount: -100, merchant: 'Demo Mart', category: '' });
	store.snap = { transactions: [row('a', now), row('b', M.shiftMonth(now, -3))], trips: [], receipts: [], recurring: [], cards: [], failed: [], people: [] } as any;
	store.pickMonth(now);
});
test('oldest left, one coming month right, no gap for a month with no payment', async () => {
	mount(MonthBar, { target: document.body }); await tick(); flushSync();
	expect(months()).toEqual([-3, -2, -1, 0, 1].map((n) => M.shiftMonth(now, n)));
	expect(document.querySelector('[aria-pressed="true"]')!.getAttribute('data-m')).toBe(now);
});
test('a tap picks the month and tells the page; nothing older than now is cut when only this month has payments', async () => {
	const seen = vi.fn();
	mount(MonthBar, { target: document.body, props: { onpick: seen } }); await tick(); flushSync();
	(document.querySelector(`[data-m="${M.shiftMonth(now, -1)}"]`) as HTMLElement).click(); flushSync();
	expect(store.filter.month).toBe(M.shiftMonth(now, -1));
	expect(seen).toHaveBeenCalledOnce();
	store.snap = { ...store.snap, transactions: [] } as any; await tick(); flushSync();
	expect(months()).toEqual([now, M.shiftMonth(now, 1)]);
});
