// A change of the user stays on the screen while data from before it is still on its way. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';

const snapshots: ((v: { text: string; etag: string } | null) => void)[] = [];
const posts: ((v: unknown) => void)[] = [];
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/'), params: {}, status: 200, state: {} } }));
vi.mock('#lib/api.ts', async (real) => ({
	...(await real<object>()),
	getSnapshot: () => new Promise((ok) => snapshots.push(ok as never)),
	api: { get: async () => ({}), post: () => new Promise((ok) => posts.push(ok)) }
}));
const { store } = await import('#lib/store.svelte.ts');
const { flushSync } = await import('svelte');

const data = (tracked: boolean) => ({ owner: 'a', transactions: [{ id: 't', date: '2026-12-01', amount: -5, tracked }], receipts: [], trips: [], vehicles: [], failed: [] });
const tick = () => new Promise((ok) => setTimeout(ok, 0));
beforeEach(() => {
	snapshots.length = posts.length = 0;
	store.snap = data(false) as never;
});

test('data that was asked for before a change does not take the change back', async () => {
	const first = store.refresh(true);
	await tick();
	expect(snapshots.length).toBe(1);
	const saved = store.setReviewed(['t'], true);
	flushSync();
	expect(store.transactions[0].tracked).toBe(true);
	// The old answer comes while the change is being saved.
	snapshots[0]({ text: JSON.stringify(data(false)), etag: '1' });
	await tick();
	expect(store.transactions[0].tracked).toBe(true);
	posts[0]({});
	await saved;
	await tick();
	// Then the data is asked for again, and that one counts.
	expect(snapshots.length).toBe(2);
	expect(store.transactions[0].tracked).toBe(true);
	snapshots[1]({ text: JSON.stringify(data(true)), etag: '2' });
	await first;
	await tick();
	expect(store.transactions[0].tracked).toBe(true);
});

test('also when the change is saved before the old answer comes', async () => {
	const first = store.refresh(true);
	await tick();
	const saved = store.setReviewed(['t'], true);
	posts[0]({});
	await saved;
	snapshots[0]({ text: JSON.stringify(data(false)), etag: '1' });
	await tick();
	expect(store.transactions[0].tracked).toBe(true);
	expect(snapshots.length).toBe(2);
	snapshots[1]({ text: JSON.stringify(data(true)), etag: '2' });
	await first;
	expect(store.transactions[0].tracked).toBe(true);
});
