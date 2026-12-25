// Faults that a bug hunt proved once (lock, log out, counts, pop-up), on made-up data.
import 'fake-indexeddb/auto';
let flushSync: any, mount: any, unmount: any;
import { beforeEach, expect, test, vi } from 'vitest';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn() }));
vi.mock('$app/env', () => ({ version: 'v1' }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/'), params: {}, status: 200, state: {} } }));
(globalThis as any).ResizeObserver ??= class { observe() {} disconnect() {} };
const J = (b: unknown, status = 200) => new Response(JSON.stringify(b), { status });
const settle = (ms: number) => new Promise((r) => setTimeout(r, ms));
beforeEach(async () => { vi.resetModules(); ({ flushSync, mount, unmount } = await import('svelte')); localStorage.clear(); document.body.innerHTML = ''; });

test('a lock owed, page started offline: network back -> lock is delivered and finger offered', async () => {
	const { setTransport } = await import('#lib/p2/client.ts');
	localStorage.setItem('pw2.fingerprint', JSON.stringify({ user: 'anu', id: 'aa', salt: 'bb' }));
	localStorage.setItem('pw.mustLock', 'true');
	let up = false, away = false; const log: string[] = [];
	setTransport(async (u: string, i: any) => {
		if (!up) throw new TypeError('Failed to fetch');
		const p = u.replace('/api/v1', '');
		const csrf = i.headers['x-pw-csrf'];
		if (p === '/auth/session') return J({ username: 'anu', unlocked: !away, csrf: 'T' });
		if (i.method === 'POST' && csrf !== 'T') { log.push(p + ' 403'); return J({ error: 'csrf' }, 403); }
		if (p === '/auth/away') { away = true; log.push('away ok'); return J({ locked: true }); }
		return J({});
	});
	const Login = (await import('#lib/sections/Login.svelte')).default;
	const c = mount(Login as any, { target: document.body, props: { onlogin() {} } });
	await settle(100); up = true; window.dispatchEvent(new Event('online')); await settle(300); flushSync();
	await settle(4500);
	unmount(c);
	expect(away).toBe(true);
});

test('log out in Security with the server off is remembered', async () => {
	const { setTransport } = await import('#lib/p2/client.ts');
	setTransport(async () => { throw new TypeError('Failed to fetch'); });
	const S = (await import('#lib/shell/SecurityCard.svelte')).default;
	mount(S as any, { target: document.body }); await settle(100); flushSync();
	const b = [...document.querySelectorAll('button')].find((x) => x.textContent!.trim() === 'Log out')!;
	b.click(); await settle(300);
	setTransport(async () => J({ username: 'anu', unlocked: true, csrf: 'T' }));
	const { api } = await import('#lib/api.ts');
	const s: any = await api.get('/session');
	expect(s.loggedIn).toBe(false);
});

test('counts follow the picked category', async () => {
	const { store } = await import('#lib/store.svelte.ts');
	const t = (id: string, category: string) => ({ id, category, subcategory: '', amount: -100, date: '2026-12-10', status: 'settled', bank: 'X', accountType: 'checking', last4: '1', text: '', description: '' });
	store.snap = { receipts: [], transactions: [t('a', 'Petrol'), t('b', 'Food')], accounts: [] } as any;
	store.picks = [{ c: 'Food', s: '' }]; flushSync();
	const K = (await import('#lib/sections/KindFilter.svelte')).default;
	mount(K as any, { target: document.body }); flushSync();
	const txt = document.body.textContent!.replace(/\s+/g, ' ');
	store.setFilterPart('kinds', 'petrol'); flushSync();
	expect(txt).not.toContain('Petrol');
});

test('a username in the times', async () => {
	const { route } = await import('#lib/ui-time.ts');
	expect(route('/api/v1/admin/users/demo/disable')).not.toContain('demo');
});

test('an app that ended with a hidden window of it open', async () => {
	const a = await import('#lib/autolock.ts');
	a.choose(60, 'lock'); a.beat(false, 1_000_000);
	const open = true; // the hidden window holds pw.open
	expect(a.over(false, 1_000_000 + 3_600_000, true, open)).toBe(true);
});

test('two looks at once ask for the finger once', async () => {
	const { setTransport } = await import('#lib/p2/client.ts');
	localStorage.setItem('pw2.fingerprint', JSON.stringify({ user: 'anu', id: 'aaaa', salt: 'bbbb' }));
	let up = false;
	setTransport(async (u: string) => {
		if (!up) throw new TypeError('x');
		await settle(100);
		return u.endsWith('/auth/session') ? J({ username: 'anu', unlocked: false, csrf: 'T' }) : J({});
	});
	let asks = 0;
	Object.defineProperty(navigator, 'credentials', { configurable: true, value: { get: () => { asks++; return new Promise(() => {}); } } });
	const Login = (await import('#lib/sections/Login.svelte')).default;
	const c = mount(Login as any, { target: document.body, props: { onlogin() {} } });
	await settle(100); up = true;
	window.dispatchEvent(new Event('online')); document.dispatchEvent(new Event('visibilitychange'));
	await settle(500); unmount(c);
	expect(asks).toBe(1);
});

test('missing item is not called fees', async () => {
	const P = (await import('#lib/receipts/BillPaper.svelte')).default;
	mount(P as any, { target: document.body, props: { bare: true, compact: true, receipt: { id: 'r', items: [{ line: 1, name: 'Seat A1', description: 'Seat A1', amount: 250 }], fees: [{ label: 'Fee', amount: 20 }], taxes: [], total: 520, printedTotal: 520 } } });
	flushSync(); const x = document.body.textContent!.replace(/\s+/g, ' ');
	expect(x).not.toMatch(/Fees and tax\s*270/);
});

test('a closed pop-up stays closed when one photo is done', async () => {
	const { setTransport } = await import('#lib/p2/client.ts');
	setTransport(async () => J({ stage: 'reading', step: 'think', text: '', thought: 'x', model: 'm', tokens: 1, tokens_in: 1, seconds: 1 }));
	const { store } = await import('#lib/store.svelte.ts');
	const set = (r: any[]) => { store.snap = { receipts: r, txns: [], accounts: [] } as any; flushSync(); };
	set([{ id: 'a', scanning: true }, { id: 'b', scanning: true }]);
	const D = (await import('#lib/shell/BillDock.svelte')).default;
	const c = mount(D as any, { target: document.body }); flushSync(); await settle(100);
	(document.querySelector('.dock .x') as HTMLElement).click(); flushSync(); await settle(500);
	const shut = !document.querySelector('.dock');
	set([{ id: 'a', scanning: true }, { id: 'b', total: 5 }]); await settle(50); flushSync();
	const back = !!document.querySelector('.dock'); unmount(c);
	expect(back).toBe(false);
});
