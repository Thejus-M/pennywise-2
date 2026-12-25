// Lock (or log out) after the app is left: closed, or another app or tab in front.
//
// The page cannot count time once it is closed, so it tells the server as it goes: this browser's
// session is locked in N seconds. The server keeps to it, also when the page never comes back. When
// the page does come back it looks at the time itself, so one second is one second.
//
// Android can end the app with no word to the page (swiped away in the list of apps). So an open
// page also notes the time each second (`beat`), and a page that starts looks how old that note is.
import { p2, setCsrf } from '#lib/p2/client.ts';
import * as finger from '#lib/auth/fingerprint.ts';

/** Seconds; -1: only the server's own lock after a time with no use. */
export const AFTER = [
	[-1, 'Only after 30 minutes of no use'],
	[0, 'Right away'],
	[1, 'After 1 second'],
	[5, 'After 5 seconds'],
	[10, 'After 10 seconds'],
	[30, 'After 30 seconds'],
	[60, 'After 1 minute'],
	[300, 'After 5 minutes'],
	[900, 'After 15 minutes'],
	[3600, 'After 1 hour']
] as const;
export type How = 'lock' | 'out';

const SET = 'pw.autolock', LEFT = 'pw.leftAt', SEEN = 'pw.seenAt', MUST = 'pw.mustLock';
/** A camera, a file picker or a bank's code in another app: the page waits this long at least. */
const BUSY = 300;
/** A reload leaves the page too. The server waits this long before it locks. */
const GRACE = 5;

const read = (k: string) => {
	try {
		return JSON.parse(localStorage.getItem(k) ?? 'null');
	} catch {
		return null;
	}
};
const write = (k: string, v: unknown) => {
	try {
		if (v === null) localStorage.removeItem(k);
		else localStorage.setItem(k, JSON.stringify(v));
	} catch {
		/* storage is blocked */
	}
};

/** With a fingerprint and no choice yet: one minute. Without one the password would be asked each time. */
export function choice(): { after: number; how: How } {
	const s = read(SET);
	const after = AFTER.some(([n]) => n === s?.after) ? s.after : finger.saved() ? 60 : -1;
	return { after, how: s?.how === 'out' ? 'out' : 'lock' };
}
export const choose = (after: number, how: How) => write(SET, { after, how });

/** Until when a leaving is the app's own doing: it opened another window by itself. */
let held = 0;
finger.onAsk((asking) => (asking ? hold(90_000) : release()));
/** A set-up is open that sends the user to another app (the codes app): a short leaving keeps it. */
let kept = false;
export const keepOpen = (on: boolean) => (kept = on);
/** This page locks or logs out by itself and loads again: that is not one more leaving. */
let ending = false;
export const end = () => (ending = true);
/** The app opens another window by itself (a picker, the finger check): that is not leaving. */
export const hold = (ms = 5000) => (held = Date.now() + ms);
/** The picker closed: a leaving from here on is a real one. */
export const release = () => (held = 0);
/** A new login: nothing of an earlier leaving counts. */
export function fresh() {
	held = 0;
	ending = false;
	write(LEFT, null);
	write(MUST, null);
	beat(false);
}
/** The page is open and in use now. */
export function beat(busy: boolean, now = Date.now()) {
	if (ending) return;
	const { after } = choice();
	write(SEEN, after < 0 ? null : { at: now, wait: busy || kept ? Math.max(after, BUSY) : after });
}
const waitFor = (after: number, busy: boolean, now: number) => (busy || kept || now < held ? Math.max(after, BUSY) : after);

export function left(busy: boolean, now = Date.now()) {
	const { after } = choice();
	if (after < 0 || ending) return;
	const wait = waitFor(after, busy, now);
	write(LEFT, { at: now, wait });
	void p2('/auth/away', { body: { after: Math.max(wait, GRACE) }, keepalive: true }).catch(() => undefined);
}

/** Back again: is the time over? `reload`: the page only loaded again. `start`: a page that
 *  starts; the one before it may have ended with no word. `other`: another window is open, and only
 *  one in sight writes the note, each second: an old note says that nobody used any of them. */
export function over(reload = false, now = Date.now(), start = false, other = false): boolean {
	if (start && mustLock()) return true;
	const left = read(LEFT);
	const seen = !left && start ? read(SEEN) : null;
	const l = left ?? (seen && other ? { ...seen, wait: Math.max(seen.wait, GRACE) } : seen);
	held = 0;
	if (!l || choice().after < 0) return false;
	const gone = (now - l.at) / 1000;
	// A clock that was set back proves nothing: lock.
	return gone < 0 || (gone >= l.wait && !(reload && gone < GRACE));
}
/** In time: the server forgets the lock that it had planned. */
export async function back() {
	const l = read(LEFT);
	if (!l) return;
	for (const wait of [0, 1000, 3000]) {
		if (wait) await new Promise((r) => setTimeout(r, wait));
		if (read(LEFT)?.at !== l.at) return; // left again since then
		try {
			await p2('/auth/away', { body: {} });
			if (read(LEFT)?.at === l.at) write(LEFT, null);
			return;
		} catch {
			/* no network for a moment: once more, else the server locks a page in use */
		}
	}
}
/** Too late: this browser's session is locked now. Other devices stay as they are. */
export async function lockNow() {
	// Until the server says so, the lock is still owed: the next start asks for it again.
	write(MUST, true);
	write(LEFT, null);
	write(SEEN, null);
	const say = () => p2('/auth/away', { body: { after: 0 }, timeout: 6000 });
	try {
		await say().catch(async (e) => {
			// A page that just started has no token yet.
			if (e?.status !== 403) throw e;
			const s = await p2('/auth/session', { timeout: 6000 });
			if (s?.csrf) setCsrf(s.csrf);
			await say();
		});
		write(MUST, null);
	} catch (e) {
		// No session, or locked already: nothing is left to lock.
		if ([401, 423].includes((e as { status?: number })?.status ?? 0)) write(MUST, null);
	}
}
/** The lock could not even be asked for (no network at the start): it is owed. */
export const owe = () => write(MUST, true);
/** A lock that the server has not heard yet. */
export const mustLock = () => read(MUST) === true;

/** Is another window of the app open? Then its notes say nothing about an app that ended.
 *  A browser gives a window's lock back by itself, also when the window is killed. */
export async function another(): Promise<boolean> {
	try {
		const open = (await navigator.locks.query()).held?.some((l) => l.name === 'pw.open') ?? false;
		void navigator.locks.request('pw.open', { mode: 'shared' }, () => new Promise(() => undefined)).catch(() => undefined);
		return open;
	} catch {
		return false;
	}
}
