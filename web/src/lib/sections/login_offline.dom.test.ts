// With no server the login still offers the fingerprint, for the data saved on this device.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { flushSync, mount, unmount } from 'svelte';
import { beforeEach, expect, test, vi } from 'vitest';
import * as finger from '#lib/auth/fingerprint.ts';
import * as device from '#lib/device.ts';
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
