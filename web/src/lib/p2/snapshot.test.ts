import { afterEach, expect, test, vi } from 'vitest';
import { setTransport } from './client.ts';
import { failedParts, forgetViews, loadViews } from './snapshot.ts';

let broken: string[] = [];
let status = 500;
const answer = (url: string) => {
	const path = url.replace('/api/v1/views/', '').split('?')[0];
	if (broken.includes(path)) return new Response('{"message":"no"}', { status });
	const body: Record<string, unknown> = { txns: { txns: [] }, trips: { trips: [{ id: 't1' }], never: [] }, settings: { settings: {} } };
	return new Response(JSON.stringify(body[path] ?? {}));
};
setTransport(vi.fn(async (url: string) => answer(url)));

afterEach(() => {
	broken = [];
	status = 500;
	forgetViews();
});

test('a part that fails keeps what it showed, and is named', async () => {
	await loadViews();
	broken = ['trips'];
	const v = await loadViews();
	expect(v.trips.trips).toHaveLength(1);
	expect(failedParts).toEqual(['trips']);
	broken = [];
	await loadViews();
	expect(failedParts).toEqual([]);
});

test('nothing of the last user stays after a log out', async () => {
	await loadViews();
	forgetViews();
	broken = ['trips'];
	expect((await loadViews()).trips.trips).toEqual([]);
});

test('settings are never made up, and a log out is never a missing part', async () => {
	broken = ['settings'];
	await expect(loadViews()).rejects.toThrow();
	broken = ['trips'];
	status = 401;
	await expect(loadViews()).rejects.toThrow();
});
