// the start of the page. Made-up data only.
import 'fake-indexeddb/auto';
import { beforeEach, expect, test, vi } from 'vitest';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));
vi.mock('$app/env', () => ({ version: 'v1' }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/'), params: {}, status: 200, state: {} } }));

let setTransport: any, api: any, d: typeof import('#lib/device.ts'), store: any;
const base: Record<string, any> = {
	accounts: { accounts: [] }, cards: { cards: [] }, categories: { categories: [] }, bills: { bills: [] },
	people: { people: [], names: [] }, trips: { trips: [], never: [] }, recurring: { series: [], suggestions: [] },
	settings: { settings: {} }, goods: { goods: [] }, guesses: { guesses: [] }, banks: { banks: [] }
};
const J = (b: unknown, status = 200) => new Response(JSON.stringify(b), { status });
const pathOf = (u: string) => u.replace('/api/v1/views/', '').replace('/api/v1', '').split('?')[0];
let cookie: string | null = null, up = true, reads = 0;
const inner: any[] = [];
beforeEach(async () => {
	vi.resetModules();
	inner.length = 0; reads = 0;
	up = true; cookie = null;
	({ setTransport } = await import('#lib/p2/client.ts'));
	const { setChangesFactory } = await import('#lib/p2/bridge.ts');
	({ api } = await import('#lib/api.ts'));
	d = await import('#lib/device.ts');
	({ store } = await import('#lib/store.svelte.ts'));
	setChangesFactory(() => { const h = { onmessage: null, onopen: null, onerror: null, close() {} }; inner.push(h); return h as any; });
	setTransport(async (url: string) => {
		if (!up) throw new TypeError('Failed to fetch');
		const p = pathOf(url);
		if (p === '/auth/logout') { cookie = null; return J({}); }
		if (!cookie) return J({ message: 'log in' }, 401);
		if (p === '/auth/session') return J({ username: cookie, unlocked: true, csrf: 'T' });
		if (p === 'txns') { reads++; return J({ txns: [{ id: cookie + '1', account_id: 'a', booked_on: '2026-12-09', amount_minor: -100, text: 'SHOP OF ' + cookie }] }); }
		return J(base[p] ?? {});
	});
	await d.openDevice(); await d.lock();
});



test('L3 the first read hangs: later the server answers and the page still shows data', async () => {
	cookie = 'asha'; await d.enter('asha', 'password of asha');
	let hang = true, asked = 0;
	// The time limit of a read, made short; a hung request ends only when it is aborted, as in a browser.
	const limit = AbortSignal.timeout.bind(AbortSignal);
	vi.spyOn(AbortSignal, 'timeout').mockImplementation((ms) => limit(Math.min(ms, 60)));
	setTransport(async (url: string, i: RequestInit) => {
		asked++;
		if (hang) return new Promise((_ok, no) => i.signal?.addEventListener('abort', () => no(new DOMException('t', 'TimeoutError'))));
		const p = pathOf(url);
		if (p === '/auth/session') return J({ username: 'asha', unlocked: true });
		return J(p === 'txns' ? { txns: [] } : (base[p] ?? {}));
	});
	store.init(); await vi.waitFor(() => expect(asked).toBeGreaterThan(8));
	hang = false;
	inner.at(-1).onopen(); void store.refresh();
	await new Promise((r) => setTimeout(r, 300));
	expect(store.loading && !store.snap).toBe(false); // true keeps the splash
	store.stop();
});
