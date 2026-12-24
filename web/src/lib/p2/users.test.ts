import { beforeEach, expect, test, vi } from 'vitest';
import { setTransport } from './client.ts';
import { buildSnapshot, forgetViews, loadViews } from './snapshot.ts';
import { handle, snapshotText, invalidate } from './bridge.ts';
import { categorySpend, tripsInPeriod, periodSummary } from '../insights.ts';

const base: Record<string, any> = {
	accounts: { accounts: [] }, cards: { cards: [] }, categories: { categories: [] }, txns: { txns: [] }, bills: { bills: [] },
	people: { people: [], contacts: [] }, trips: { trips: [], never: [] }, recurring: { series: [], suggestions: [] },
	settings: { settings: {} }, goods: { goods: [] }, guesses: { guesses: [] }
};
const J = (b: unknown, status = 200) => new Response(JSON.stringify(b), { status });
const pathOf = (u: string) => u.replace('/api/v1/views/', '').replace('/api/v1', '').split('?')[0];
beforeEach(() => { forgetViews(); invalidate(); });

test('W1 a load that ends after the log out leaves nothing for the next user', async () => {
	let user = 'A', slow: (() => void) | null = null, held = false;
	setTransport(async (url) => {
		const p = pathOf(url);
		if (p === '/auth/logout' || p === '/auth/login') return J({ csrf: 'x' });
		const who = user;
		if (p === 'trips') {
			if (who === 'B') return J({ message: 'no' }, 500);
			return J({ trips: [{ id: 't-A', name: 'TRIP OF A', start_on: '2026-12-01', end_on: '2026-12-02' }], never: [] });
		}
		// A's slowest answer was made before the log out and arrives after it.
		if (p === 'goods' && who === 'A' && !held) { held = true; await new Promise<void>((r) => (slow = r)); }
		return J(base[p] ?? {});
	});
	const first = snapshotText(null).catch(() => null);
	await vi.waitFor(() => expect(slow).toBeTruthy());
	await handle('POST', '/logout', {});
	user = 'B';
	slow!(); await first;
	await handle('POST', '/login', { username: 'b', password: 'p' });
	const s = JSON.parse((await snapshotText(null))!.text);
	expect(s.failed).toEqual(['trips']);
	expect(s.trips.map((t: any) => t.name)).toEqual([]);
});

test('W2 a budget for one trip keeps the budgets of the others when trips did not load', async () => {
	let sent: any = null;
	setTransport(async (url, init) => {
		const p = pathOf(url);
		if (p === '/commands') { sent = JSON.parse(String(init.body)); return J({}); }
		if (p === 'trips') return J({ message: 'no' }, 500);
		if (p === 'settings') return J({ settings: { 'trip.category_budgets': { goa: { Food: 100 }, ooty: { Food: 200 } } } });
		return J(base[p] ?? {});
	});
	await handle('POST', '/txdb', { args: ['trip-budget', 'goa', 'Food', '150'] });
	expect(sent.args.value).toEqual({ goa: { Food: 150 }, ooty: { Food: 200 } });
});

test('W3 a payment with a never line is counted once: trip or everyday', async () => {
	setTransport(async (url) => {
		const p = pathOf(url);
		if (p === 'accounts') return J({ accounts: [{ id: 'a', name: 'S', last4: '1234', kind: 'savings', institution: 'SBI', balance_minor: 0 }] });
		if (p === 'categories') return J({ categories: [{ id: 'g', name: 'Groceries' }, { id: 's', name: 'Shopping' }] });
		if (p === 'txns') return J({ txns: [{ id: 'x', account_id: 'a', booked_on: '2026-12-09', amount_minor: -40200, text: 'KIRANA', category_id: 'g', flow: 'spend' }] });
		// What trip::list gives for the item split of `never_category_first_in_an_item_split`.
		if (p === 'trips') return J({ never: ['g'], trips: [{ id: 't', name: 'Goa', start_on: '2026-12-09', end_on: '2026-12-10', spent_minor: 10050, by_category: [['s', 10050]], txns: [{ id: 'x', how: 'date', my_minor: 10050, rest_minor: 30150, rest_by_category: [['g', 30150]], amount_minor: -40200 }] }] });
		return J(base[p] ?? {});
	});
	const s = buildSnapshot(await loadViews());
	const everyday = periodSummary(s.transactions, '2026-12') as any;
	const trip = tripsInPeriod(s.transactions, s.trips, '2026-12');

	expect(trip[0].amount).toBe(trip[0].total);
	expect(everyday.spent + s.trips[0].total).toBe(402);
	expect(categorySpend(s.transactions, '2026-12')).toMatchObject([{ name: 'Groceries', amount: 301.5 }]);
});
test('W4 the session ends during a write; the next user signs in: no data of the first', async () => {
	let user = 'A', ended = false;
	setTransport(async (url) => {
		const p = pathOf(url);
		if (p === '/auth/login') { ended = false; return J({ csrf: 'x' }); }
		if (ended) return J({ message: 'log in' }, 401);
		if (p === 'trips') return user === 'B' ? J({ message: 'no' }, 500) : J({ trips: [{ id: 't-A', name: 'TRIP OF A', start_on: '2026-12-01', end_on: '2026-12-02' }], never: [] });
		return J(base[p] ?? {});
	});
	await snapshotText(null);
	ended = true;
	await handle('POST', '/txdb', { args: ['person-add', 'Asha'] }).catch(() => null);
	user = 'B';
	await handle('POST', '/login', { username: 'b', password: 'p' });
	const s = JSON.parse((await snapshotText(null))!.text);
	expect(s.trips).toEqual([]);
});
test('W5 the cookie now belongs to another user (login in a second tab)', async () => {
	let user = 'A';
	setTransport(async (url) => {
		const p = pathOf(url);
		if (p === '/auth/session') return J({ username: user });
		if (p === 'trips') return user === 'B' ? J({ message: 'no' }, 500) : J({ trips: [{ id: 't-A', name: 'TRIP OF A', start_on: '2026-12-01', end_on: '2026-12-02' }], never: [] });
		return J(base[p] ?? {});
	});
	await snapshotText(null);
	user = 'B'; invalidate();
	await expect(snapshotText(null)).rejects.toThrow(); // the page signs out and starts again
	expect(JSON.parse((await snapshotText(null))!.text).trips).toEqual([]);
});
