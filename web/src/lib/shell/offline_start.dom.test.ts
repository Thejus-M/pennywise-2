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

test('L1 log out with the server off, then another user opens their saved data; the server comes back', async () => {
	await d.enter('asha', 'password of asha'); await d.setSaved('snapshot', 'e\n' + JSON.stringify({ owner: 'asha', transactions: [] })); await d.lock();
	cookie = 'ravi'; await d.enter('ravi', 'password of ravi');
	up = false; // ravi logs out in Settings
	await api.post('/logout').catch(() => null); await d.lock();
	expect(await d.enterOffline('asha', 'password of asha')).toBe('open');
	store.init(); store.offline = true;
	await new Promise((r) => setTimeout(r, 100));
	up = true; inner[0].onopen?.(); await store.refresh();
	await new Promise((r) => setTimeout(r, 200));
	store.stop();
	expect(await d.getSaved('snapshot')).not.toContain('SHOP OF ravi');
});

test('L2 opened with the server off: when the stream opens, the page loads the new data', async () => {
	cookie = 'asha'; await d.enter('asha', 'password of asha');
	await d.setSaved('snapshot', 'e\n' + JSON.stringify({ owner: 'asha', transactions: [] }));
	up = false;
	store.init();
	await vi.waitFor(() => expect(store.offline).toBe(true), 5000);
	up = true; inner.at(-1).onopen(); inner.at(-1).onmessage(7);
	await vi.waitFor(() => expect(reads).toBeGreaterThan(0), 5000); // it asked for the data
	expect(store.offline).toBe(false);
	store.stop();
});


// ---- the whole layout ----
async function open() {
	document.body.innerHTML = '<div id="splash"></div>';
	const { mount, createRawSnippet, flushSync } = await import('svelte');
	const Layout = (await import('../../routes/+layout.svelte')).default;
	mount(Layout as any, { target: document.body, props: { children: createRawSnippet(() => ({ render: () => '<p>PAGE</p>' })) } });
	flushSync();
}
const gone = () => !document.getElementById('splash');
const settle = (ms: number) => new Promise((r) => setTimeout(r, ms));

test('P1 nobody logged in, server on: the login shows and the splash goes', async () => {
	await open(); await settle(2200);
	expect(gone()).toBe(true); expect(document.body.textContent).toContain('Forgot the password?');
});
test('P2 server off, nothing open here: the login shows and the splash goes', async () => {
	up = false; await open(); await settle(2200);
	expect(gone()).toBe(true); expect(document.body.textContent).toContain('Forgot the password?');
});
test('P3 server off, data saved: the page shows', async () => {
	await d.enter('asha', 'password of asha'); await d.setSaved('snapshot', 'e\n' + JSON.stringify({ owner: 'asha', transactions: [] }));
	up = false; await open(); await settle(2200);
	expect(gone()).toBe(true); expect(document.body.textContent).toContain('PAGE');
});
test('P5 server off, log out in Settings, server on: the next start asks for the password', async () => {
	cookie = 'ravi'; await d.enter('ravi', 'password of ravi');
	up = false; await api.post('/logout').catch(() => null); await d.lock();
	up = true; await open(); await settle(2200);
	expect(document.body.textContent).toContain('Forgot the password?');
});
