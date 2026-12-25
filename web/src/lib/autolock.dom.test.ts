// Leaving the app locks it after the time that the user chose.
import { beforeEach, expect, test, vi } from 'vitest';
import * as a from './autolock.ts';

let sent: unknown[] = [];
beforeEach(() => {
	localStorage.clear();
	a.over();
	sent = [];
	globalThis.fetch = vi.fn(async (_u: unknown, i?: RequestInit) => {
		sent.push(JSON.parse(String(i?.body ?? '{}')));
		return new Response('{}', { status: 200 });
	}) as unknown as typeof fetch;
});

test('no choice: nothing is sent and nothing locks', () => {
	a.left(false, 1000);
	expect(sent).toEqual([]);
	expect(a.over(false, 9e12)).toBe(false);
});
test('one second is one second, and a reload is not leaving', () => {
	a.choose(1, 'lock');
	a.left(false, 10_000);
	expect(sent).toEqual([{ after: 5 }]);
	expect(a.over(false, 10_900)).toBe(false);
	expect(a.over(false, 11_000)).toBe(true);
	expect(a.over(true, 11_500)).toBe(false);
	expect(a.over(true, 20_000)).toBe(true);
	expect(a.over(false, 5_000)).toBe(true); // the clock went back
});
test('a photo or a bank fetch gives five minutes', () => {
	a.choose(0, 'out');
	a.hold();
	a.left(false, 0);
	expect(a.over(false, 299_000)).toBe(false);
	a.left(true, 0);
	expect(a.over(false, 301_000)).toBe(true);
	a.left(false, 0);
	expect(a.over(false, 0)).toBe(true);
});
test('with a fingerprint and no choice it is one minute; the choice of the user wins', () => {
	localStorage.setItem('pw2.fingerprint', JSON.stringify({ user: 'anu', id: 'x', salt: 'y' }));
	expect(a.choice()).toEqual({ after: 60, how: 'lock' });
	a.choose(-1, 'lock');
	expect(a.choice().after).toBe(-1);
});

test('an old finger check does not make a later leaving longer', () => {
	a.choose(0, 'lock');
	a.hold();
	const later = Date.now() + 60_000;
	a.left(false, later);
	expect(a.over(false, later)).toBe(true);
});
test('back in time: with no network it is told again, and only then forgotten', async () => {
	vi.useFakeTimers();
	a.choose(60, 'lock');
	a.left(false);
	let n = 0;
	globalThis.fetch = vi.fn(async () => {
		if (++n === 1) throw new TypeError('no network');
		return new Response('{}', { status: 200 });
	}) as unknown as typeof fetch;
	const done = a.back();
	await vi.advanceTimersByTimeAsync(10);
	expect(localStorage.getItem('pw.leftAt')).not.toBeNull();
	await vi.advanceTimersByTimeAsync(1500);
	await done;
	vi.useRealTimers();
	expect(n).toBe(2);
	expect(localStorage.getItem('pw.leftAt')).toBeNull();
});
