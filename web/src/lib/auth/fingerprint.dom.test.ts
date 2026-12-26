// The finger opens a locked vault of a session that is logged in, and nothing else.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeEach, expect, test, vi } from 'vitest';
import * as finger from './fingerprint.ts';
import * as device from '#lib/device.ts';

const secret = new Uint8Array(32).fill(7).buffer;
const cred = (results: any, enabled = true) => ({ rawId: new Uint8Array([1, 2, 3, 4, 5, 6, 7, 8, 250]).buffer, getClientExtensionResults: () => ({ prf: { enabled, results } }) });
let sent: [string, any][] = [];
let answer: any = {};
const creds = { create: vi.fn(), get: vi.fn() };

beforeEach(() => {
	localStorage.clear();
	sent = [];
	answer = { ok: true };
	creds.create.mockReset();
	creds.get.mockReset();
	Object.defineProperty(navigator, 'credentials', { value: creds, configurable: true });
	globalThis.fetch = vi.fn(async (url: any, init: any) => {
		sent.push([String(url).replace(/^.*\/api\/v1/, ''), JSON.parse(init?.body ?? '{}')]);
		return new Response(JSON.stringify(answer), { status: 200, headers: { 'content-type': 'application/json' } });
	}) as any;
});

test('turn on, unlock, and the secret is never kept in the browser', async () => {
	creds.create.mockResolvedValue(cred(undefined));
	creds.get.mockResolvedValue(cred({ first: secret }));
	expect(await finger.turnOn('anu', 'the password')).toBe(true);
	const [path, body] = sent[0];
	expect([path, body.password, body.id]).toEqual(['/auth/fingerprint', 'the password', 'AQIDBAUGBwj6']);
	expect(JSON.stringify(localStorage)).not.toContain(body.prf);
	expect(JSON.stringify(localStorage)).not.toContain('the password');
	expect(finger.saved('anu')).not.toBeNull();
	expect(finger.saved('other')).toBeNull();
	answer = { unlocked: true };
	expect(await finger.unlock('anu')).toBe('open');
	expect(sent[1]).toEqual(['/auth/fingerprint/unlock', { id: body.id, prf: body.prf }]);
	// The finger or the screen lock is always asked for.
	expect(creds.get.mock.calls.every(([o]: any) => o.publicKey.userVerification === 'required')).toBe(true);
});
test('a stop is no error; a removed one is forgotten; a browser with no secret says so', async () => {
	creds.create.mockResolvedValue(cred({ first: secret }));
	await finger.turnOn('anu', 'pw');
	creds.get.mockRejectedValue(Object.assign(new Error('x'), { name: 'NotAllowedError' }));
	expect(await finger.unlock('anu')).toBe('stopped');
	creds.get.mockResolvedValue(cred({ first: secret }));
	answer = { unlocked: false, gone: true };
	expect(await finger.unlock('anu')).toBe('gone');
	expect(finger.saved()).toBeNull();
	creds.create.mockResolvedValue(cred(undefined, false));
	await expect(finger.turnOn('anu', 'pw')).rejects.toThrow('cannot use the fingerprint');
	expect(finger.saved()).toBeNull();
});

test('with no server the finger opens the saved data, but not after a log out', async () => {
	const opens = vi.spyOn(device, 'enterFinger').mockResolvedValue(true);
	creds.create.mockResolvedValue(cred({ first: secret }));
	creds.get.mockResolvedValue(cred({ first: secret }));
	await finger.turnOn('anu', 'pw');
	const asked = sent.length;
	expect(finger.offlineUser()).toBe('anu');
	expect(await finger.unlock('anu', async () => null)).toBe('offline');
	expect(opens).toHaveBeenCalledTimes(1);
	expect(sent.length).toBe(asked); // the secret goes nowhere
	// The network goes in the middle of the unlock.
	globalThis.fetch = vi.fn(async () => { throw new TypeError('no network'); }) as any;
	expect(await finger.unlock('anu')).toBe('offline');
	finger.loggedOut();
	expect(finger.offlineUser()).toBe('');
	expect(await finger.unlock('anu', async () => null)).toBe('nothing');
	expect(await finger.unlock('anu')).toBe('nothing');
	// The server answers again, and this browser is logged out.
	expect(await finger.unlock('anu', async () => '')).toBe('out');
	expect(opens).toHaveBeenCalledTimes(2);
	finger.loggedIn('demo');
	expect(finger.offlineUser()).toBe('');
	finger.loggedIn('anu');
	expect(await finger.unlock('anu', async () => null)).toBe('offline');
	opens.mockResolvedValue(false);
	expect(await finger.unlock('anu', async () => null)).toBe('nothing');
	opens.mockRestore();
});
