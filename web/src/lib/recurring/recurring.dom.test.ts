// The recurring list and its form. Made-up data only.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, tick } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/bills'), params: {}, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import { runWrite } from '#lib/p2/writes.ts';
import { setTransport } from '#lib/p2/client.ts';
import Card from './RecurringCard.svelte';
import { groupOf, monthly, stateLine } from './words.ts';

const p2 = { kind: 'rent', payee_id: 'p1', account_id: null, category_id: 'c1', amount_minor: -1800000, tolerance_pct: 25, cadence: 'monthly', start_on: '2026-01-03', note: 'flat' };
const rent = { id: 'r1', name: 'Rent', title: 'Rent', amount: 18000, perMonth: 18000, out: true, active: true, state: 'paid', cadence: 'monthly', every: 1, unit: 'month', paidOn: '2026-12-03', nextOn: '2027-01-03', next: '2027-01-03', dueOn: '2026-12-03', lastPaid: '2026-12-03', hits: [{ id: 't1', date: '2026-12-03', amount: 18000 }], category: '', subcategory: '', p2 };
const pay = { ...rent, id: 'r2', name: 'Salary', title: 'Salary', amount: 72000, perMonth: 72000, out: false, state: 'late', dueOn: '2026-12-20', hits: [] };
const btn = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === t || b.getAttribute('aria-label')?.startsWith(t)) as HTMLButtonElement;
const settle = async () => { for (let i = 0; i < 8; i++) await tick(); flushSync(); };
let w: any;
beforeEach(() => {
	document.body.innerHTML = '';
	store.wide = false; store.offline = false; store.toasts = [];
	store.snap = { transactions: [], recurring: [rent, pay], recurringFound: [{ payeeId: 'p9', name: 'Demo Gym', amount: 1500, out: true, cadence: 'monthly', count: 5, category: '', subcategory: '', p2: { payee_id: 'p9', account_id: null, category_id: null, amount_minor: -150000, cadence: 'monthly', start_on: '2026-12-05' } }], receiptCategories: [], cards: [], people: [], trips: [], receipts: [], failed: [] } as any;
	w = vi.spyOn(store, 'write').mockResolvedValue({ cmd: 'c1' });
	w.mockClear();
});
test('the words: a bill is paid, a salary comes in, and only money out is in the total', () => {
	expect(stateLine(rent)).toMatch(/^Paid 03-Dec · next 03-Jan/);
	expect(stateLine(pay)).toMatch(/^Not come in · expected 20-Dec/);
	expect(groupOf({ ...rent, active: false })).toBe('ended');
	expect(monthly([rent, pay, { ...rent, active: false }])).toBe(18000);
});
test('a late salary is no unpaid bill in the badge', () => expect(store.recurringLate).toBe(0));
test('Change sends back all it does not show', async () => {
	mount(Card, { target: document.body }); flushSync();
	[...document.querySelectorAll<HTMLButtonElement>('.line')].find((b) => b.textContent!.includes('Rent'))!.click(); flushSync();
	btn('Change').click(); await settle();
	const f = document.querySelectorAll<HTMLInputElement>('#rec-form input');
	f[1].value = '19,500'; f[1].dispatchEvent(new Event('input', { bubbles: true })); flushSync();
	document.querySelector('#rec-form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); await settle();
	const [name, json] = w.mock.calls[0][0];
	expect(name).toBe('recurring-save');
	expect(JSON.parse(json)).toEqual({ id: 'r1', txn: '', f: { ...p2, name: 'Rent', amount_minor: -1950000 } });
});
test('a payee that comes back: Add opens the form filled in, No asks never again', async () => {
	mount(Card, { target: document.body }); flushSync();
	btn('Add').click(); await settle();
	btn('Demo Gym is not recurring').click(); await settle();
	expect(w.mock.calls[0][0]).toEqual(['recurring-dismiss', 'p9']);
	btn('Add Demo Gym').click(); await settle();
	expect(document.querySelector<HTMLInputElement>('#rec-form input')!.value).toBe('Demo Gym');
});
test('the commands: end, go on, remove', async () => {
	const seen: any[] = [];
	setTransport(async (_u, i) => { seen.push(JSON.parse(String(i.body))); return new Response('{}'); });
	const ctx = { views: {} as any, snap: store.snap };
	await runWrite(['recurring-end', 'r1', '2026-12-25'], ctx);
	await runWrite(['recurring-end', 'r1', ''], ctx);
	await runWrite(['recurring-remove', 'r1'], ctx);
	expect(seen.map((s) => [s.name, s.args])).toEqual([['recurring.end', { id: 'r1', ended_on: '2026-12-25' }], ['recurring.end', { id: 'r1', ended_on: null }], ['recurring.remove', { id: 'r1' }]]);
});
