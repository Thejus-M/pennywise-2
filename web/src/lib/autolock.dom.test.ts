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
	const later = Date.now() + 61_000;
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

test('an app that Android ended without a word locks at its next start', () => {
	for (const [after, gap, locked] of [[0, 400, true], [1, 1100, true], [60, 30_000, false], [60, 61_000, true], [-1, 9e9, false]] as const) {
		localStorage.clear();
		a.choose(after, 'lock');
		a.beat(false, 1_000_000);
		expect(a.over(false, 1_000_000 + gap, true), `${after} after ${gap}`).toBe(locked);
	}
	// A reload is no new start, a bank fetch gets its time, and a page that only comes back does not look.
	a.choose(0, 'lock');
	a.beat(false, 0);
	expect(a.over(true, 2000, true)).toBe(false);
	expect(a.over(false, 2000)).toBe(false);
	a.beat(true, 0);
	expect(a.over(false, 200_000, true)).toBe(false);
});

test('a finger check just before the end of the app does not leave it open for minutes', () => {
	localStorage.clear();
	a.choose(1, 'lock');
	a.hold();
	a.beat(false);
	expect(a.over(false, Date.now() + 2000, true)).toBe(true);
});

test('a lock that the server did not hear is still owed at the next start', async () => {
	a.choose(60, 'lock');
	const works = globalThis.fetch;
	globalThis.fetch = vi.fn(async () => { throw new TypeError('no network'); }) as unknown as typeof fetch;
	await a.lockNow();
	expect(a.mustLock()).toBe(true);
	expect(a.over(false, Date.now(), true)).toBe(true);
	globalThis.fetch = works;
	await a.lockNow();
	expect(a.mustLock()).toBe(false);
	expect(a.over(false, Date.now(), true)).toBe(false);
});
test('a set-up that sends the user to another app stays; a page that ends by itself notes nothing', () => {
	a.fresh();
	a.choose(1, 'lock');
	a.keepOpen(true);
	a.left(false, 0);
	expect(a.over(false, 200_000)).toBe(false);
	a.left(false, 0); // and again
	expect(a.over(false, 200_000)).toBe(false);
	a.keepOpen(false);
	a.fresh();
	a.end();
	a.left(false, 0);
	expect(localStorage.getItem('pw.leftAt')).toBeNull();
	a.fresh();
});
