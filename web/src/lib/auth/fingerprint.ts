// The phone's own unlock (finger, face or screen lock) opens the vault again after it locked.
//
// It never logs in: the server takes it only from a browser that is logged in already, so the
// password and the two-step code still guard the account. The phone's authenticator holds a
// secret that comes out only after the finger check (WebAuthn, the PRF extension). The server
// keeps the vault's key wrapped by that secret, and not the secret.
import { noAnswer, onNoSession, P2Error, p2, setCsrf } from '#lib/p2/client.ts';
import * as device from '#lib/device.ts';

type Saved = { user: string; id: string; salt: string };
const KEY = 'pw2.fingerprint';

const b64 = (b: ArrayBuffer | Uint8Array) => btoa(String.fromCharCode(...new Uint8Array(b as ArrayBuffer)));
const url = (b: ArrayBuffer) => b64(b).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
const raw = (s: string) => Uint8Array.from(atob(s.replace(/-/g, '+').replace(/_/g, '/')), (c) => c.charCodeAt(0));
const rnd = (n: number) => crypto.getRandomValues(new Uint8Array(n));

/** The fingerprint that is set up in this browser for this user. */
export function saved(user?: string): Saved | null {
	try {
		const s = JSON.parse(localStorage.getItem(KEY) ?? 'null') as Saved | null;
		return s?.id && s.salt && (user === undefined || s.user === user) ? s : null;
	} catch {
		return null;
	}
}
function keep(s: Saved | null) {
	try {
		if (s) localStorage.setItem(KEY, JSON.stringify(s));
		else localStorage.removeItem(KEY);
	} catch {
		/* storage is blocked: it is asked for again */
	}
}

/** Does this device have a finger, face or screen lock that a web page can ask for? */
export async function possible(): Promise<boolean> {
	try {
		// A passkey belongs to a name: an address in numbers cannot have one.
		if (/^[\d.]+$|:/.test(location.hostname)) return false;
		return !!globalThis.isSecureContext && !!(await globalThis.PublicKeyCredential?.isUserVerifyingPlatformAuthenticatorAvailable?.());
	} catch {
		return false;
	}
}

const NO_SECRET = 'This browser cannot use the fingerprint for the vault. On Android, use Chrome with a Google account and a screen lock.';
const stopped = (e: unknown) => (e as Error)?.name === 'NotAllowedError' || (e as Error)?.name === 'AbortError';

/** The name of a browser error goes to the server's own log: a phone has no other place to look. */
export async function trouble(step: string, e: unknown): Promise<boolean> {
	const name = String((e as Error)?.name ?? 'Error').replace(/[^A-Za-z]/g, '').slice(0, 40) || 'Error';
	try {
		// A page that just started has no token yet.
		setCsrf((await p2('/auth/session')).csrf);
		await p2('/auth/trouble', { body: { step, name } });
		return true;
	} catch {
		return false;
	}
}

const NOT_NOW = 'pw2.fingerprint.no';
/** Ask after a login with the password? Not when it is on (also for another user of this device), not possible here, or refused before. */
export async function offerTo(user: string): Promise<boolean> {
	try {
		return !saved() && localStorage.getItem(NOT_NOW) !== user && (await possible());
	} catch {
		return false;
	}
}
export function notNow(user: string) {
	try {
		localStorage.setItem(NOT_NOW, user);
	} catch {
		/* storage is blocked */
	}
}

/** The secret behind the finger check; null when the user stopped it. */
async function ask(id: Uint8Array<ArrayBuffer>, salt: Uint8Array<ArrayBuffer>): Promise<string | null> {
	hold(true);
	try {
		const got = (await navigator.credentials.get({
			publicKey: {
				challenge: rnd(32),
				rpId: location.hostname,
				allowCredentials: [{ type: 'public-key', id, transports: ['internal'] }],
				userVerification: 'required',
				timeout: 60_000,
				extensions: { prf: { eval: { first: salt } } }
			}
		})) as PublicKeyCredential | null;
		const first = got?.getClientExtensionResults().prf?.results?.first;
		if (!first) throw new Error(NO_SECRET);
		return b64(first as ArrayBuffer);
	} catch (e) {
		void trouble('finger check', e);
		if (stopped(e)) return null;
		throw e;
	} finally {
		hold(false);
	}
}

/** Set by autolock.ts: the finger check is not leaving the app. */
let hold: (asking: boolean) => unknown = () => undefined;
export const onAsk = (f: (asking: boolean) => unknown) => (hold = f);
/** The password changed: the server took every fingerprint away. True when this browser had one. */
export function forget(): boolean {
	const had = !!saved();
	keep(null);
	return had;
}

/** Turn it on for this device. False: the user stopped it. */
export async function turnOn(user: string, password: string): Promise<boolean> {
	hold(true);
	const salt = rnd(32);
	let made: PublicKeyCredential | null;
	try {
		made = (await navigator.credentials.create({
			publicKey: {
				rp: { name: 'Pennywise', id: location.hostname },
				user: { id: rnd(16), name: user, displayName: `${user} (unlock)` },
				challenge: rnd(32),
				pubKeyCredParams: [{ type: 'public-key', alg: -7 }, { type: 'public-key', alg: -257 }],
				authenticatorSelection: { authenticatorAttachment: 'platform', residentKey: 'required', userVerification: 'required' },
				timeout: 60_000,
				extensions: { prf: { eval: { first: salt } } }
			}
		})) as PublicKeyCredential | null;
	} catch (e) {
		void trouble('finger set up', e);
		if (stopped(e)) return false;
		throw e;
	} finally {
		hold(false);
	}
	if (!made) return false;
	const prf = made.getClientExtensionResults().prf;
	if (prf?.enabled === false) throw new Error(NO_SECRET);
	// Some phones give the secret at once, the others at the next finger check.
	const secret = prf?.results?.first ? b64(prf.results.first as ArrayBuffer) : await ask(new Uint8Array(made.rawId), salt);
	if (!secret) return false;
	const id = url(made.rawId);
	await p2('/auth/fingerprint', { body: { password, id, prf: secret } });
	keep({ user, id, salt: b64(salt) });
	loggedIn(user);
	await device.addFinger(user, password, secret);
	return true;
}

/** After a log out the password is needed once. The server knows that; with no server this mark tells. */
const OUT = 'pw2.fingerprint.out';
export function loggedOut() {
	try {
		localStorage.setItem(OUT, '1');
	} catch {
		/* storage is blocked: then nothing is saved here either */
	}
}
// Logged out from another device, or by the server: whichever request hears it first.
onNoSession(loggedOut);
/** This user is logged in, so their finger works again. The finger of another user stays out. */
export function loggedIn(user: string) {
	try {
		if (saved(user)) localStorage.removeItem(OUT);
	} catch {
		/* storage is blocked */
	}
}
/** A log out in any window of this browser counts until the next login with the password. */
export function isOut(): boolean {
	try {
		return !!localStorage.getItem(OUT);
	} catch {
		return false;
	}
}
/** The user whose saved data the finger may open with no server, else ''. */
export function offlineUser(): string {
	try {
		return localStorage.getItem(OUT) ? '' : (saved()?.user ?? '');
	} catch {
		return '';
	}
}

/** Open the vault with the finger. 'gone': it no longer works here, so the password is needed.
 *  With no server it opens the data saved on this device ('offline'), or finds none ('nothing').
 *  `session`: who is logged in, asked after the finger check; null when the server does not answer. */
export async function unlock(user: string, session?: () => Promise<string | null>): Promise<'open' | 'offline' | 'nothing' | 'out' | 'stopped' | 'gone'> {
	const s = saved(user);
	if (!s) return 'gone';
	// Another window logged out: this page still shows the button from before.
	if (isOut()) return 'out';
	const prf = await ask(raw(s.id), raw(s.salt));
	if (!prf) return 'stopped';
	if (isOut()) return 'out';
	const alone = async () => (offlineUser() === user && (await device.enterFinger(user, prf)) ? 'offline' : 'nothing');
	if (session) {
		const now = await session();
		if (now === null) return alone();
		if (now !== user) return 'out';
	}
	let r;
	try {
		r = await p2('/auth/fingerprint/unlock', { body: { id: s.id, prf }, timeout: 10_000 });
	} catch (e) {
		if (e instanceof P2Error && !noAnswer(e.status)) throw e; // the server refused
		return alone();
	}
	if (r.unlocked) {
		await device.enterFinger(user, prf);
		return 'open';
	}
	keep(null);
	return 'gone';
}

export async function turnOff(): Promise<void> {
	const s = saved();
	if (s) await p2('/auth/fingerprint/remove', { body: { id: s.id } });
	keep(null);
}
