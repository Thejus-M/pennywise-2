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

test('P4 a user is open here but no snapshot is saved, and the server hangs: the splash goes', async () => {
	await d.enter('asha', 'password of asha');
	// as in a browser: a hung request ends only when its own time limit aborts it
	setTransport((_u: string, i: RequestInit) => new Promise((_ok, no) => i.signal?.addEventListener('abort', () => no(new DOMException('t', 'TimeoutError')))));
	await open(); await settle(9000);
	expect(gone()).toBe(true);
}, 30_000);
