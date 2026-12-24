// What this device keeps for the time the server is out of reach: the last snapshot, small
// reads and bill photos. All of it is encrypted (AES-GCM) and kept per user.
//
// Each user has a data key, made here. While the user is logged in, the browser holds that key
// in a form that no script can read out (`key`), so the app opens at once. The same key is also
// kept wrapped by a key made from the login password (`wrap`). A log out removes only `key`: the
// data stays, and the password opens it again, also with no server.
//
// WebCrypto needs a safe address (https or localhost). On any other address nothing is saved.
// The service worker uses this file too: no window and no localStorage in here.

type Wrap = { salt: Uint8Array<ArrayBuffer>; iv: Uint8Array<ArrayBuffer>; data: ArrayBuffer; rounds: number };
type User = { name: string; key?: CryptoKey; wrap?: Wrap };
type Box = { iv: Uint8Array<ArrayBuffer>; data: ArrayBuffer };
type Meta = { size: number; at: number; type: string };

const DB = 'pennywise-device';
const ROUNDS = 600_000;
/** Photos: this much at most, the oldest go first. */
export const PHOTO_LIMIT = 200 * 1024 * 1024;
const PHOTO = 'img:';

let me: { name: string; key: CryptoKey } | null = null;

export const safePlace = () => !!globalThis.crypto?.subtle && typeof indexedDB !== 'undefined';
/** True when something can be saved and read now. */
export const ready = () => me !== null;

// ---- IndexedDB ------------------------------------------------------------------

let dbp: Promise<IDBDatabase> | null = null;
function db(): Promise<IDBDatabase> {
	return (dbp ??= new Promise<IDBDatabase>((ok, no) => {
		const req = indexedDB.open(DB, 1);
		req.onupgradeneeded = () => {
			for (const s of ['users', 'boxes', 'meta', 'now']) req.result.createObjectStore(s);
		};
		req.onsuccess = () => {
			// A newer page wants another version: let go.
			req.result.onversionchange = () => {
				req.result.close();
				dbp = null;
			};
			ok(req.result);
		};
		req.onerror = () => no(req.error);
	}).catch((e) => {
		dbp = null;
		throw e;
	}));
}
async function tx<T>(stores: string[], mode: IDBTransactionMode, run: (t: IDBTransaction) => IDBRequest<T> | void): Promise<T | undefined> {
	const d = await db();
	return new Promise((ok, no) => {
		const t = d.transaction(stores, mode);
		const req = run(t);
		t.oncomplete = () => ok(req ? req.result : undefined);
		t.onerror = t.onabort = () => no(t.error);
	});
}
const getUser = (name: string) => tx<User | undefined>(['users'], 'readonly', (t) => t.objectStore('users').get(name));
const putUser = (u: User) =>
	tx(['users', 'now'], 'readwrite', (t) => {
		t.objectStore('users').put(u, u.name);
		if (u.key) t.objectStore('now').put(u.name, 'user');
	});
/** Everything of one user: names start with "user|". */
const mine = (user: string, name = '') => IDBKeyRange.bound(`${user}|${name}`, `${user}|${name}\uffff`);
const dropData = (user: string) =>
	tx(['boxes', 'meta'], 'readwrite', (t) => {
		t.objectStore('boxes').delete(mine(user));
		t.objectStore('meta').delete(mine(user));
	});

// ---- keys -----------------------------------------------------------------------

const rnd = (n: number) => crypto.getRandomValues(new Uint8Array(n));
const bytes = (s: string) => new TextEncoder().encode(s);
const usable = (raw: BufferSource) => crypto.subtle.importKey('raw', raw, 'AES-GCM', false, ['encrypt', 'decrypt']);

async function fromPassword(password: string, salt: Uint8Array<ArrayBuffer>, rounds: number): Promise<CryptoKey> {
	const base = await crypto.subtle.importKey('raw', bytes(password), 'PBKDF2', false, ['deriveKey']);
	return crypto.subtle.deriveKey({ name: 'PBKDF2', hash: 'SHA-256', salt, iterations: rounds }, base, { name: 'AES-GCM', length: 256 }, false, ['encrypt', 'decrypt']);
}
async function wrapKey(raw: BufferSource, password: string, user: string): Promise<Wrap> {
	const salt = rnd(16), iv = rnd(12);
	const kek = await fromPassword(password, salt, ROUNDS);
	return { salt, iv, rounds: ROUNDS, data: await crypto.subtle.encrypt({ name: 'AES-GCM', iv, additionalData: bytes(user) }, kek, raw) };
}
/** The data key, or null when the password does not open it. */
async function unwrapKey(w: Wrap | undefined, password: string, user: string): Promise<ArrayBuffer | null> {
	if (!w) return null;
	try {
		const kek = await fromPassword(password, w.salt, w.rounds);
		return await crypto.subtle.decrypt({ name: 'AES-GCM', iv: w.iv, additionalData: bytes(user) }, kek, w.data);
	} catch {
		return null;
	}
}

// ---- users ----------------------------------------------------------------------

/** Open what is here for the user who is logged in on this device. Their name, or null. */
export async function openDevice(): Promise<string | null> {
	me = null;
	if (!safePlace()) return null;
	try {
		const name = await tx<string | undefined>(['now'], 'readonly', (t) => t.objectStore('now').get('user'));
		const u = name ? await getUser(name) : undefined;
		me = u?.key ? { name: u.name, key: u.key } : null;
	} catch {
		/* storage is blocked */
	}
	return me?.name ?? null;
}

/** After a login that the server accepted: open this user's data with the password. A password
 *  that does not open it (it was changed on another device) starts again with no data. */
export async function enter(name: string, password: string): Promise<void> {
	if (!safePlace()) return;
	try {
		const old = await getUser(name);
		const raw = await unwrapKey(old?.wrap, password, name);
		if (raw) return void (await use({ ...old!, key: await usable(raw) }));
		await dropData(name);
		const fresh = rnd(32);
		await use({ name, key: await usable(fresh), wrap: await wrapKey(fresh, password, name) });
	} catch {
		/* storage is blocked: the app works without it */
	}
}

/** The server knows the user, but there was no password here (a session from before this file, or
 *  the demo). The key has no wrapped copy, so a log out removes the data. */
export async function claim(name: string): Promise<void> {
	if (!safePlace() || me?.name === name) return;
	try {
		const old = await getUser(name);
		if (old?.key) return void (await use(old));
		// Saved data that only the password opens stays closed until the next login.
		if (old?.wrap) return;
		await dropData(name);
		await use({ name, key: await usable(rnd(32)) });
	} catch {
		/* storage is blocked */
	}
}

/** With no server: does this name and password open data that is saved here? */
export async function enterOffline(name: string, password: string): Promise<'open' | 'wrong' | 'none'> {
	if (!safePlace()) return 'none';
	try {
		const want = name.trim().toLowerCase();
		const users = (await tx<User[]>(['users'], 'readonly', (t) => t.objectStore('users').getAll())) ?? [];
		const u = users.find((x) => x.name.toLowerCase() === want && x.wrap);
		if (!u) return 'none';
		const raw = await unwrapKey(u.wrap, password, u.name);
		if (!raw) return 'wrong';
		await use({ ...u, key: await usable(raw) });
		return 'open';
	} catch {
		return 'none';
	}
}

/** The password changed on this device: the same data opens with the new one. */
export async function changePassword(name: string, old: string, now: string): Promise<void> {
	if (!safePlace()) return;
	try {
		const u = await getUser(name);
		const raw = await unwrapKey(u?.wrap, old, name);
		if (!raw) return void (await enter(name, now));
		await use({ name, key: await usable(raw), wrap: await wrapKey(raw, now, name) });
	} catch {
		/* storage is blocked */
	}
}

async function use(u: User) {
	await putUser(u);
	me = { name: u.name, key: u.key! };
}

/** Log out: the data stays encrypted, and only the password opens it again. With no wrapped key
 *  nothing could open it, so it goes. */
export async function lock(): Promise<void> {
	const name = me?.name;
	me = null;
	if (!name) return;
	try {
		const u = await getUser(name);
		if (u?.wrap) await tx(['users'], 'readwrite', (t) => void t.objectStore('users').put({ name, wrap: u.wrap }, name));
		else {
			await tx(['users'], 'readwrite', (t) => void t.objectStore('users').delete(name));
			await dropData(name);
		}
		// Another tab may have another user by now: only this user's mark goes.
		const now = await tx<string | undefined>(['now'], 'readonly', (t) => t.objectStore('now').get('user'));
		if (now === name) await tx(['now'], 'readwrite', (t) => void t.objectStore('now').delete('user'));
	} catch {
		/* storage is blocked */
	}
}

// ---- data -----------------------------------------------------------------------

async function put(name: string, data: BufferSource, size: number, type = ''): Promise<void> {
	const who = me;
	if (!who) return;
	try {
		const iv = rnd(12);
		const id = `${who.name}|${name}`;
		const box: Box = { iv, data: await crypto.subtle.encrypt({ name: 'AES-GCM', iv, additionalData: bytes(id) }, who.key, data) };
		const meta: Meta = { size, at: Date.now(), type };
		await tx(['boxes', 'meta'], 'readwrite', (t) => {
			t.objectStore('boxes').put(box, id);
			t.objectStore('meta').put(meta, id);
		});
	} catch {
		/* full or blocked: the app works without it */
	}
}
async function read(name: string): Promise<ArrayBuffer | null> {
	const who = me;
	if (!who) return null;
	try {
		const id = `${who.name}|${name}`;
		const box = await tx<Box | undefined>(['boxes'], 'readonly', (t) => t.objectStore('boxes').get(id));
		return box ? await crypto.subtle.decrypt({ name: 'AES-GCM', iv: box.iv, additionalData: bytes(id) }, who.key, box.data) : null;
	} catch {
		return null; // another key wrote it, or storage is blocked
	}
}
async function drop(name: string): Promise<void> {
	const id = me && `${me.name}|${name}`;
	if (!id) return;
	await tx(['boxes', 'meta'], 'readwrite', (t) => {
		t.objectStore('boxes').delete(id);
		t.objectStore('meta').delete(id);
	}).catch(() => undefined);
}

export async function getSaved(name: string): Promise<string | null> {
	const b = await read(name);
	return b ? new TextDecoder().decode(b) : null;
}
export function setSaved(name: string, value: string): Promise<void> {
	const b = bytes(value);
	return put(name, b, b.length);
}

export async function getPhoto(path: string): Promise<{ data: ArrayBuffer; type: string } | null> {
	const data = await read(PHOTO + path);
	if (!data || !me) return null;
	const id = `${me.name}|${PHOTO}${path}`;
	const meta = await tx<Meta | undefined>(['meta'], 'readonly', (t) => t.objectStore('meta').get(id)).catch(() => undefined);
	return { data, type: meta?.type || 'image/jpeg' };
}
export async function setPhoto(path: string, data: ArrayBuffer, type: string, limit = PHOTO_LIMIT): Promise<void> {
	await put(PHOTO + path, data, data.byteLength, type);
	const all = await photos();
	let total = all.reduce((s, p) => s + p.size, 0);
	for (const p of all.sort((a, b) => a.at - b.at)) {
		if (total <= limit) break;
		await drop(PHOTO + p.path);
		total -= p.size;
	}
}
export const dropPhoto = (path: string) => drop(PHOTO + path);

/** The photos of this user that are here. */
export async function photos(): Promise<(Meta & { path: string })[]> {
	const who = me;
	if (!who) return [];
	const range = mine(who.name, PHOTO);
	const out: (Meta & { path: string })[] = [];
	await tx(['meta'], 'readonly', (t) => {
		const req = t.objectStore('meta').openCursor(range);
		req.onsuccess = () => {
			const c = req.result;
			if (!c) return;
			out.push({ ...(c.value as Meta), path: String(c.key).slice(who.name.length + 1 + PHOTO.length) });
			c.continue();
		};
	}).catch(() => undefined);
	return out;
}
