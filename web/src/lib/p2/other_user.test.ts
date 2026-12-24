// One user never gets the data of another, and the page never says that old data is new. Made-up data only.
import 'fake-indexeddb/auto';
import { beforeEach, expect, test } from 'vitest';
import { setTransport, setCsrf } from './client.ts';
import { forgetViews } from './snapshot.ts';
import { handle, snapshotText, invalidate, setChangesFactory, BridgeEvents } from './bridge.ts';
import * as d from '../device.ts';
import { csvField } from '../csv.ts';

const base: Record<string, any> = {
	accounts: { accounts: [] }, cards: { cards: [] }, categories: { categories: [] }, txns: { txns: [] }, bills: { bills: [] },
	people: { people: [], contacts: [] }, trips: { trips: [], never: [] }, recurring: { series: [], suggestions: [] },
	settings: { settings: {} }, goods: { goods: [] }, guesses: { guesses: [] }, banks: { banks: [] }
};
const J = (b: unknown, status = 200) => new Response(JSON.stringify(b), { status });
const pathOf = (u: string) => u.replace('/api/v1/views/', '').replace('/api/v1', '').split('?')[0];
beforeEach(async () => { forgetViews(); invalidate(); setCsrf(''); await d.openDevice(); await d.lock(); });

test('A1 the user changes between two pages of payments: no row of the other user', async () => {
	let user = 'asha';
	const row = (who: string, i: number) => ({ id: `${who}-${i}`, account_id: 'a', booked_on: '2026-12-09', amount_minor: -100, text: `SHOP OF ${who}` });
	setTransport(async (url) => {
		const p = pathOf(url);
		if (p === '/auth/session') return J({ username: user, unlocked: true });
		if (p === 'txns') {
			if (!url.includes('before=')) { const r = J({ txns: Array.from({ length: 500 }, (_, i) => row(user, i)) }); user = 'ravi'; return r; }
			return J({ txns: [row(user, 999)] });
		}
		return J(base[p] ?? {});
	});
	const text = await snapshotText(null).then((r) => r!.text, () => '');
	expect(text).not.toContain('SHOP OF ravi');
});

test('A2 opened with the server off, the server comes back: a write has the CSRF token', async () => {
	let up = false; let sent: string | undefined;
	setTransport(async (url, init) => {
		if (!up) throw new TypeError('Failed to fetch');
		const p = pathOf(url);
		if (p === '/auth/session') return J({ username: 'asha', unlocked: true, csrf: 'TOKEN' });
		if (p === '/commands') { sent = (init.headers as any)['x-pw-csrf']; return sent === 'TOKEN' ? J({}) : J({ message: 'missing or wrong CSRF token' }, 403); }
		return J(base[p] ?? {});
	});
	await handle('GET', '/session').catch(() => null); // what the layout does at the start
	up = true;
	await snapshotText(null); // the refresh once the server is back
	await handle('POST', '/txdb', { args: ['person-add', 'Meera'] }).catch(() => null);
	expect(sent).toBe('TOKEN');
});

test('A3 a change made while the stream was down is loaded after the reconnect', async () => {
	let shops = ['ONE'];
	setTransport(async (url) => {
		const p = pathOf(url);
		if (p === '/auth/session') return J({ username: 'asha', unlocked: true });
		if (p === 'txns') return J({ txns: shops.map((s, i) => ({ id: s, account_id: 'a', booked_on: '2026-12-09', amount_minor: -100 - i, text: s })) });
		return J(base[p] ?? {});
	});
	const inner: any[] = [];
	setChangesFactory(() => { const h = { onmessage: null, onopen: null, onerror: null, close() {} }; inner.push(h); return h as any; });
	const a = new BridgeEvents(); inner[0].onmessage(5);
	const first = await snapshotText(null);
	a.close();
	shops = ['ONE', 'TWO']; // seq 6 on the server, nobody listens
	const b = new BridgeEvents(); inner[1].onmessage(6);
	const next = await snapshotText(first!.etag); // the store's refresh on open
	b.close();
	expect(next?.text ?? '').toContain('TWO');
});

test('A4 the banks list after a login of another user in another tab', async () => {
	let user = 'asha';
	setTransport(async (url) => {
		const p = pathOf(url);
		if (p === '/auth/session') return J({ username: user, unlocked: true });
		if (p === 'banks') return J({ banks: [{ id: 'b-' + user, label: 'BANK OF ' + user }] });
		return J(base[p] ?? {});
	});
	await snapshotText(null);
	user = 'ravi';
	const r = await handle('GET', '/banks').catch(() => null);
	expect(JSON.stringify(r)).not.toContain('BANK OF ravi');
});

test('B1 a password change in a session with no wrapped key keeps the saved data', async () => {
	await d.claim('meera');
	await d.setSaved('snapshot', 'CHAIR');
	await d.changePassword('meera', 'old password 1', 'new password 2');
	expect(await d.getSaved('snapshot')).toBe('CHAIR');
});

test('B3 the disk takes no writes: a log out still leaves the device closed', async () => {
	await d.enter('kiran', 'password one 1');
	const put = IDBObjectStore.prototype.put;
	IDBObjectStore.prototype.put = () => { throw new DOMException('full', 'QuotaExceededError'); };
	try { await d.lock(); } finally { IDBObjectStore.prototype.put = put; }
	expect(await d.openDevice()).toBeNull();
});

test('C1 the CSV has two decimals', () => {
	expect(csvField(-900)).toBe('-900.00');
	expect(csvField(12.5)).toBe('12.50');
});

