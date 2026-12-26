// With no server the login still offers the fingerprint, for the data saved on this device.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { flushSync, mount, unmount } from 'svelte';
import { beforeEach, expect, test, vi } from 'vitest';
import * as finger from '#lib/auth/fingerprint.ts';
import * as device from '#lib/device.ts';
import * as autolock from '#lib/autolock.ts';
import { handle, lockedUser, logOutHere, openedOffline } from '#lib/p2/bridge.ts';
import Login from './Login.svelte';

const secret = new Uint8Array(32).fill(7).buffer;
const settle = async () => {
	for (let i = 0; i < 20; i++) await new Promise((r) => setTimeout(r, 0));
	flushSync();
};
beforeEach(() => {
	localStorage.clear();
	document.body.innerHTML = '';
	localStorage.setItem('pw2.fingerprint', JSON.stringify({ user: 'anu', id: 'AQID', salt: 'AQID' }));
	const get = async () => ({ getClientExtensionResults: () => ({ prf: { results: { first: secret } } }) });
	Object.defineProperty(navigator, 'credentials', { value: { get: vi.fn(get) }, configurable: true });
	globalThis.fetch = vi.fn(async () => {
		throw new TypeError('no network');
	}) as any;
});
const button = () => [...document.querySelectorAll('button')].find((b) => /Open with your fingerprint/.test(b.textContent ?? ''));

test('no server: a tap on the fingerprint opens the saved data', async () => {
	const opens = vi.spyOn(device, 'enterFinger').mockResolvedValue(true);
	const onlogin = vi.fn();
	const app = mount(Login, { target: document.body, props: { onlogin } });
	await settle();
	expect(navigator.credentials.get).not.toHaveBeenCalled(); // a phone wakes before its network: only a tap asks
	button()!.click();
	await settle();
	expect(opens).toHaveBeenCalledWith('anu', expect.any(String));
	expect(onlogin).toHaveBeenCalledWith(true);
	unmount(app);
	opens.mockRestore();
});

test('no server, after a log out: only the password', async () => {
	finger.loggedOut();
	const app = mount(Login, { target: document.body, props: { onlogin: vi.fn() } });
	await settle();
	expect(button()).toBeUndefined();
	unmount(app);
});

const json = (o: any, status = 200) => new Response(JSON.stringify(o), { status, headers: { 'content-type': 'application/json' } });

test('a log out that is owed (the time was over, no server): only the password', async () => {
	autolock.choose(0, 'out');
	logOutHere(); // as the start of the page does
	autolock.owe();
	const app = mount(Login, { target: document.body, props: { onlogin: vi.fn() } });
	await settle();
	expect(button()).toBeUndefined();
	unmount(app);
});

test('logged out from another device: the finger check that hears it is the last one', async () => {
	const opens = vi.spyOn(device, 'enterFinger').mockResolvedValue(true);
	const none = globalThis.fetch;
	globalThis.fetch = vi.fn(async () => json({ error: 'auth_failed', message: 'wrong' }, 401)) as any;
	await expect(finger.unlock('anu')).rejects.toThrow();
	expect(finger.offlineUser()).toBe('anu'); // a wrong password is no log out
	globalThis.fetch = vi.fn(async () => json({ error: 'unauthenticated', message: 'log in first' }, 401)) as any;
	await expect(finger.unlock('anu')).rejects.toThrow();
	globalThis.fetch = none;
	expect(await finger.unlock('anu')).toBe('out');
	expect(opens).not.toHaveBeenCalled();
	opens.mockRestore();
});

test('another window logged out: the button that still stands here opens nothing', async () => {
	const opens = vi.spyOn(device, 'enterFinger').mockResolvedValue(true);
	const asked: string[] = [];
	globalThis.fetch = vi.fn(async (u: any) => {
		asked.push(String(u));
		return json(/session/.test(String(u)) ? { unlocked: false, username: 'anu', csrf: 'x' } : { unlocked: true });
	}) as any;
	(navigator.credentials.get as any).mockRejectedValueOnce(Object.assign(new Error('x'), { name: 'NotAllowedError' }));
	const onlogin = vi.fn();
	const app = mount(Login, { target: document.body, props: { onlogin } });
	await settle();
	const b = [...document.querySelectorAll('button')].find((x) => /fingerprint/i.test(x.textContent ?? ''))!;
	expect(b).toBeTruthy();
	logOutHere();
	b.click();
	await settle();
	expect(asked.some((u) => /fingerprint\/unlock/.test(u))).toBe(false);
	expect(onlogin).not.toHaveBeenCalled();
	expect(opens).not.toHaveBeenCalled();
	unmount(app);
	opens.mockRestore();
});

test('the right password ends the log out also when the next answer does not come', async () => {
	finger.loggedOut();
	const enters = vi.spyOn(device, 'enter').mockResolvedValue(undefined as any);
	let logged = false;
	globalThis.fetch = vi.fn(async (u: any) => {
		if (/auth\/login/.test(String(u))) return (logged = true), json({ username: 'anu', csrf: 'x', unlocked: true });
		if (logged && /session/.test(String(u))) throw new TypeError('no network');
		return json({ error: 'unauthenticated', message: 'log in first' }, 401);
	}) as any;
	const onlogin = vi.fn();
	const app = mount(Login, { target: document.body, props: { onlogin } });
	await settle();
	const [u, p] = document.querySelectorAll('input');
	for (const [el, v] of [[u, 'Anu'], [p, 'pw']] as const) {
		el.value = v;
		el.dispatchEvent(new Event('input', { bubbles: true }));
	}
	flushSync();
	document.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
	await settle();
	expect(onlogin).toHaveBeenCalled();
	expect(finger.offlineUser()).toBe('anu');
	expect(enters).toHaveBeenCalledWith('anu', 'pw');
	unmount(app);
	enters.mockRestore();
});

test('only the proxy answers (502): the finger and the password open the saved data', async () => {
	globalThis.fetch = vi.fn(async () => json({}, 502)) as any;
	const opens = vi.spyOn(device, 'enterFinger').mockResolvedValue(true);
	expect(await finger.unlock('anu')).toBe('offline');
	opens.mockRestore();
	const typed = vi.spyOn(device, 'enterOffline').mockResolvedValue('open');
	const onlogin = vi.fn();
	const app = mount(Login, { target: document.body, props: { onlogin } });
	await settle();
	const [u, p] = document.querySelectorAll('input');
	for (const [el, v] of [[u, 'anu'], [p, 'pw']] as const) {
		el.value = v;
		el.dispatchEvent(new Event('input', { bubbles: true }));
	}
	flushSync();
	document.querySelector('form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
	await settle();
	expect(onlogin).toHaveBeenCalledWith(true);
	unmount(app);
	typed.mockRestore();
});

test('the finger works again: turned on after an earlier log out, and after a password with no server', async () => {
	await handle('POST', '/logout');
	expect(finger.offlineUser()).toBe('');
	expect(await lockedUser()).toBe('');
	openedOffline();
	finger.loggedIn('anu'); // as the login page does
	expect(await lockedUser()).toBeNull();
	expect(finger.offlineUser()).toBe('anu');
	// The server is back: the old session ends, and the password is needed once.
	globalThis.fetch = vi.fn(async (u: any) => json(/session/.test(String(u)) ? { unlocked: false, username: 'anu', csrf: 'x' } : {})) as any;
	expect(await lockedUser()).toBe('');
	expect(finger.offlineUser()).toBe('');

	localStorage.removeItem('pw2.fingerprint');
	const made = { rawId: new Uint8Array([1, 2, 3]).buffer, getClientExtensionResults: () => ({ prf: { enabled: true, results: { first: secret } } }) };
	Object.defineProperty(navigator, 'credentials', { value: { create: async () => made }, configurable: true });
	await finger.turnOn('anu', 'pw');
	expect(finger.offlineUser()).toBe('anu');
});

test('a slow server: its late answer does not ask for the finger a second time', async () => {
	let answer: any;
	globalThis.fetch = vi.fn((u: any) => (/session/.test(String(u)) ? new Promise((r) => (answer = r)) : Promise.resolve(json({})))) as any;
	(navigator.credentials.get as any).mockImplementation(() => new Promise(() => undefined));
	const app = mount(Login, { target: document.body, props: { onlogin: vi.fn() } });
	await new Promise((r) => setTimeout(r, 2100));
	flushSync();
	button()!.click();
	await settle();
	answer(json({ unlocked: false, username: 'anu', csrf: 'x' }));
	await settle();
	expect(navigator.credentials.get).toHaveBeenCalledTimes(1);
	unmount(app);
});
