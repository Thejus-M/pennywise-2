// A load that is cut, late or meant for somebody else must not cost data. Made-up data only.
import 'fake-indexeddb/auto';
import { beforeEach, expect, test } from 'vitest';
import { setTransport, setCsrf, p2 } from '../p2/client.ts';
import { forgetViews } from '../p2/snapshot.ts';
import { handle, snapshotText, invalidate, setChangesFactory, BridgeEvents, recover } from '../p2/bridge.ts';
import * as d from '../device.ts';
const mem = new Map<string,string>();
(globalThis as any).localStorage = { getItem: (k: string) => mem.get(k) ?? null, setItem: (k: string, v: string) => void mem.set(k, v), removeItem: (k: string) => void mem.delete(k) };
const base: Record<string, any> = {
	accounts: { accounts: [] }, cards: { cards: [] }, categories: { categories: [] }, txns: { txns: [] }, bills: { bills: [] },
	people: { people: [], contacts: [] }, trips: { trips: [], never: [] }, recurring: { series: [], suggestions: [] },
	settings: { settings: {} }, goods: { goods: [] }, guesses: { guesses: [] }, banks: { banks: [] }
};
const J = (b: unknown, status = 200) => new Response(JSON.stringify(b), { status });
const pathOf = (u: string) => u.replace('/api/v1/views/', '').replace('/api/v1', '').split('?')[0];
const cut = () => new Response(new ReadableStream({ start(c) { c.enqueue(new TextEncoder().encode('{"user')); setTimeout(() => c.error(new DOMException('t', 'TimeoutError')), 5); } }), { status: 200 });
beforeEach(async () => { mem.clear(); forgetViews(); invalidate(); setCsrf(''); await d.openDevice(); await d.lock(); });
const txn = (s: string) => ({ id: s, account_id: 'a', booked_on: '2026-12-09', amount_minor: -100, text: s });

function streams() {
	const inner: any[] = [];
	setChangesFactory(() => { const h = { onmessage: null, onopen: null, onerror: null, close() {} }; inner.push(h); return h as any; });
	return inner;
}
// The first of the file: it needs a page that never heard a number.
test('a change between the first read and the first seq of the stream is shown', async () => {
	let shops = ['ONE']; let gate = null as (() => void) | null; let hold = true;
	setTransport(async (url) => { const p = pathOf(url);
		if (p === '/auth/session') return J({ username: 'asha', unlocked: true });
		if (p === 'txns') return J({ txns: shops.map(txn) });
		if (p === 'goods' && hold) await new Promise<void>((r) => (gate = r));
		return J(base[p] ?? {}); });
	const inner = streams();
	const es = new BridgeEvents(); let said = 0; es.addEventListener('snapshot', () => said++);
	const one = snapshotText(null);
	while (!gate) await new Promise((r) => setTimeout(r, 1));
	shops = ['ONE', 'TWO']; // saved on another device; the stream opens only now
	inner[0].onmessage(3); hold = false; (gate as any)();
	const a = await one;
	const next = await snapshotText(a!.etag); // store.refresh of onopen
	es.close();
	expect(said).toBe(1);
	expect((next ?? a)!.text).toContain('TWO');
});

test('a change during a load is shown after the next refresh', async () => {
	let shops = ['ONE']; let gate = null as (() => void) | null; let hold = true;
	setTransport(async (url) => {
		const p = pathOf(url);
		if (p === '/auth/session') return J({ username: 'asha', unlocked: true });
		if (p === 'txns') return J({ txns: shops.map(txn) });
		if (p === 'goods' && hold) { await new Promise<void>((r) => (gate = r)); }
		return J(base[p] ?? {});
	});
	const inner: any[] = [];
	setChangesFactory(() => { const h = { onmessage: null, onopen: null, onerror: null, close() {} }; inner.push(h); return h as any; });
	const es = new BridgeEvents(); inner[0].onmessage(5);
	const one = snapshotText(null);
	while (!gate) await new Promise((r) => setTimeout(r, 1));
	shops = ['ONE', 'TWO']; inner[0].onmessage(6); hold = false; (gate as (() => void) | null)?.();
	const a = await one;
	const next = await snapshotText(a!.etag); // the queued refresh of the store
	es.close();
	expect((next ?? a)!.text).toContain('TWO');
});
test('a cut session answer does not end a good session', async () => {
	let bad = false;
	setTransport(async (url) => { const p = pathOf(url); if (p === '/auth/session') return bad ? cut() : J({ username: 'asha', unlocked: true }); return J(base[p] ?? {}); });
	await snapshotText(null); invalidate(); bad = true;
	const e = await snapshotText(null).catch((e) => e);
	expect(e.status).toBe(0);
});
test('a cut answer is an error, not an empty one', async () => {
	setTransport(async () => cut());
	await expect(p2('/views/settings')).rejects.toBeTruthy();
});
test('a cut settings answer gives no snapshot', async () => {
	setTransport(async (url) => { const p = pathOf(url); if (p === '/auth/session') return J({ username: 'asha', unlocked: true }); if (p === 'settings') return cut(); if (p === 'cards') return cut(); return J(base[p] ?? {}); });
	const r = await snapshotText(null).then(() => 'taken as good', () => 'refused');
	expect(r).toBe('refused');
});
test('recover after an offline log out keeps the new session', async () => {
	let up = false, open = true;
	setTransport(async (url) => { if (!up) throw new TypeError('x'); const p = pathOf(url);
		if (p === '/auth/logout') { open = false; return J({ ok: true }); }
		if (p === '/auth/recover') { open = true; return J({ csrf: 'N', recovery: 'R', username: 'asha' }); }
		if (p === '/auth/session') return open ? J({ username: 'asha', unlocked: true, csrf: 'N' }) : J({}, 401); return J({}); });
	await handle('POST', '/logout'); up = true;
	await recover({});
	expect(await handle('GET', '/session')).toMatchObject({ loggedIn: true });
});

test('a cut settings answer: the next write keeps the other entries', async () => {
	let bad = false; const sent: any[] = [];
	const full: any = { settings: { settings: { 'trip.category_budgets': { t1: { food: 100 }, t2: { stay: 200 } }, 'goods.merge': { a: 'b', c: 'd' } } } };
	setTransport(async (url, init) => { const p = pathOf(url);
		if (p === '/auth/session') return J({ username: 'asha', unlocked: true });
		if (p === '/commands') { sent.push(JSON.parse(String(init.body)).args); return J({}); }
		if (p === 'settings') return bad ? cut() : J(full.settings);
		return J(base[p] ?? {}); });
	bad = true;
	await handle('POST', '/txdb', { args: ['goods-merge', 'x', 'y'] }).catch(() => null);
	expect(sent.length ? sent[0].value : { a: 'b', c: 'd', x: 'y' }).toEqual({ a: 'b', c: 'd', x: 'y' });
});
test('plain http (nothing saved): a write of the old page does not go to the new user', async () => {
	let user = 'asha'; const sent: any[] = [];
	const inner: any[] = [];
	setChangesFactory(() => { const h = { onmessage: null, onopen: null, onerror: null, close() {} }; inner.push(h); return h as any; });
	setTransport(async (url, init) => { const p = pathOf(url);
		if (p === '/auth/session') return J({ username: user, unlocked: true, csrf: 'T-' + user });
		if (p === '/commands') { if ((init.headers as any)['x-pw-csrf'] !== 'T-' + user) return J({}, 403); sent.push([user, JSON.parse(String(init.body)).args]); return J({}); }
		if (p === 'settings') return J({ settings: user === 'asha' ? { 'goods.merge': { 'ITEM OF asha': 'z' } } : {} });
		return J(base[p] ?? {}); });
	await handle('GET', '/session'); await snapshotText(null);
	user = 'ravi';
	await handle('GET', '/session'); // store.connect onerror, who() is ''
	await handle('POST', '/txdb', { args: ['goods-merge', 'x', 'y'] }).catch(() => null);
	expect(JSON.stringify(sent)).not.toContain('ITEM OF asha');
});

test('an old page that reads during a login of ravi', async () => {
	let user = 'asha'; let gate: any = null;
	setTransport(async (url) => { const p = pathOf(url);
		if (p === '/auth/login') { await new Promise((r) => (gate = r)); user = 'ravi'; return J({ csrf: 'R' }); }
		if (p === '/auth/session') return J({ username: user, unlocked: true, csrf: 'T-' + user });
		return J(base[p] ?? {}); });
	const l = handle('POST', '/login', { username: 'ravi', password: 'x' });
	while (!gate) await new Promise((r) => setTimeout(r, 1));
	await snapshotText(null); // store.refresh on visibilitychange: a stopped store still does it
	gate(); await l;
	expect(await handle('GET', '/session')).toMatchObject({ loggedIn: true, username: 'ravi' });
});
