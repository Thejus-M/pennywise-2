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
type User = { name: string; key?: CryptoKey; wrap?: Wrap; /** The same key, opened by the fingerprint's secret. */ finger?: Wrap; /** Keys of passwords from before, for the photos that still wait under them (`old:`). */ old?: Wrap[] };
type Box = { iv: Uint8Array<ArrayBuffer>; data: ArrayBuffer };
type Meta = { size: number; at: number; type: string };

const DB = 'pennywise-device';
const ROUNDS = 600_000;
/** Photos: this much at most, the oldest go first. */
export const PHOTO_LIMIT = 200 * 1024 * 1024;
const PHOTO = 'img:';
/** Bill photos added with no server: they wait here until it has them. */
const OUT = 'out:';
const FIRST = 'first:';
/** A split that the user made on a photo which the server did not read yet, or not take over. */
const SPLIT = 'split:';
/** A waiting photo that only an older password opens (it was changed on another device). */
const OLD = 'old:';
/** The names that the page saves (store.svelte.ts). */
const SMALL = ['snapshot', 'savedAt', 'banks', 'about', 'pendingLinks', 'filter'];

type Who = { name: string; key: CryptoKey };
let me: Who | null = null;

export const safePlace = () => !!globalThis.crypto?.subtle && typeof indexedDB !== 'undefined';
/** True when something can be saved and read now. */
export const ready = () => me !== null;
/** Whose data is open here ('' for nobody). */
export const who = () => me?.name ?? '';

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

/** The names of one user's boxes that start with this. */
const keys = async (user: string, start: string): Promise<string[]> =>
	((await tx<IDBValidKey[]>(['meta'], 'readonly', (t) => t.objectStore('meta').getAllKeys(mine(user, start)))) ?? []).map((k) => String(k).slice(user.length + 1));
/** Everything goes but the photos that wait: those get the mark of an older key, but for `moved`. How many have it. */
async function dropRest(user: string, moved: Set<string>): Promise<number> {
	const waits = [...(await keys(user, OUT)), ...(await keys(user, SPLIT))].filter((id) => !moved.has(id));
	const old = await keys(user, OLD);
	await tx(['boxes', 'meta'], 'readwrite', (t) => {
		for (const s of ['boxes', 'meta']) {
			const at = t.objectStore(s);
			// Read first, then delete: the steps of one store run in this order.
			for (const id of waits) {
				const got = at.get(`${user}|${id}`);
				got.onsuccess = () => at.put(got.result, `${user}|${OLD}${id}`);
			}
			at.delete(IDBKeyRange.bound(`${user}|`, `${user}|${OLD}`, false, true));
			at.delete(IDBKeyRange.bound(`${user}|${OLD}\uffff`, `${user}|\uffff`));
		}
	});
	return waits.length + old.length;
}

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
	me = await current();
	return me?.name ?? null;
}

/** The user who is logged in on this device now, with their key. The service worker works for
 *  many requests at once, so it holds this value and never the shared `me`. */
export async function current(): Promise<Who | null> {
	if (!safePlace()) return null;
	try {
		const name = await tx<string | undefined>(['now'], 'readonly', (t) => t.objectStore('now').get('user'));
		const u = name ? await getUser(name) : undefined;
		return u?.key ? { name: u.name, key: u.key } : null;
	} catch {
		return null; // storage is blocked
	}
}

/** After a login that the server accepted: open this user's data with the password. A password
 *  that does not open it (it was changed on another device) starts again; the photos that wait for the
 *  server are nowhere else, so they stay for the older password (`openOld`). */
export async function enter(name: string, password: string): Promise<void> {
	if (!safePlace()) return;
	try {
		const old = await getUser(name);
		const raw = await unwrapKey(old?.wrap, password, name);
		if (raw) return void (await use({ ...old!, key: await usable(raw) }));
		const fresh = rnd(32);
		const [key, wrap] = [await usable(fresh), await wrapKey(fresh, password, name)];
		// Still open here: they move to the new key at once.
		const was = me?.name === name ? me.key : old?.key;
		const waits: [string, ArrayBuffer][] = [];
		if (was) for (const id of [...(await keys(name, OUT)), ...(await keys(name, SPLIT))]) {
			const b = await read(id, { name, key: was });
			if (b) waits.push([id, b]);
		}
		const left = await dropRest(name, new Set(waits.map(([id]) => id)));
		await use({ name, key, wrap, ...(left ? { old: [...(old?.old ?? []), ...(old?.wrap ? [old.wrap] : [])] } : {}) });
		for (const [id, b] of waits) await put(id, b, b.byteLength);
	} catch {
		/* storage is blocked: the app works without it */
	}
}

/** The fingerprint is on: its secret opens the saved data too. */
export async function addFinger(name: string, password: string, secret: string): Promise<void> {
	if (!safePlace()) return;
	try {
		const u = await getUser(name);
		const raw = await unwrapKey(u?.wrap, password, name);
		if (raw) await use({ ...u!, key: await usable(raw), finger: await wrapKey(raw, secret, name) });
	} catch {
		/* storage is blocked */
	}
}
/** The finger opens the data saved here: beside the vault, or alone with no server. */
export async function enterFinger(name: string, secret: string): Promise<boolean> {
	if (!safePlace()) return false;
	try {
		const u = await getUser(name);
		const raw = await unwrapKey(u?.finger, secret, name);
		if (raw) await use({ ...u!, key: await usable(raw) });
		return !!raw;
	} catch {
		return false; // storage is blocked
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
		if (!raw) {
			// No wrapped key (a session from before this file): the open boxes move to a new key.
			const open: [string, string][] = [];
			if (me?.name === name) for (const n of [...SMALL, ...(await splitIds()).map((id) => SPLIT + id)]) {
				const v = await getSaved(n);
				if (v !== null) open.push([n, v]);
			}
			await enter(name, now);
			for (const [n, v] of open) await setSaved(n, v);
			return;
		}
		await use({ name, key: await usable(raw), wrap: await wrapKey(raw, now, name), ...(u?.old ? { old: u.old } : {}) });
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
	const drop = () => tx(['users'], 'readwrite', (t) => void t.objectStore('users').delete(name));
	try {
		// The mark goes first, and a delete works on a full disk too: from here on nothing opens by itself.
		// Another tab may have another user by now: only this user's mark goes.
		const now = await tx<string | undefined>(['now'], 'readonly', (t) => t.objectStore('now').get('user'));
		if (now === name) await tx(['now'], 'readwrite', (t) => void t.objectStore('now').delete('user'));
		const u = await getUser(name);
		if (u?.wrap) await tx(['users'], 'readwrite', (t) => void t.objectStore('users').put({ name, wrap: u.wrap, ...(u.finger ? { finger: u.finger } : {}), ...(u.old ? { old: u.old } : {}) }, name)).catch(drop);
		else {
			await drop();
			await dropData(name);
		}
	} catch {
		/* storage is blocked */
	}
}

// ---- data -----------------------------------------------------------------------

async function put(name: string, data: BufferSource, size: number, type = '', who = me, /** Only while this box is there. */ beside = ''): Promise<void> {
	if (!who) return;
	try {
		const iv = rnd(12);
		const id = `${who.name}|${name}`;
		const box: Box = { iv, data: await crypto.subtle.encrypt({ name: 'AES-GCM', iv, additionalData: bytes(id) }, who.key, data) };
		const meta: Meta = { size, at: Date.now(), type };
		await tx(['boxes', 'meta'], 'readwrite', (t) => {
			const save = () => {
				t.objectStore('boxes').put(box, id);
				t.objectStore('meta').put(meta, id);
			};
			if (!beside) return save();
			const there = t.objectStore('meta').getKey(`${who.name}|${beside}`);
			there.onsuccess = () => void (there.result !== undefined && save());
		});
	} catch {
		/* full or blocked: the app works without it */
	}
}
async function read(name: string, who = me): Promise<ArrayBuffer | null> {
	if (!who) return null;
	try {
		const id = `${who.name}|${name}`;
		const box = await tx<Box | undefined>(['boxes'], 'readonly', (t) => t.objectStore('boxes').get(id));
		return box ? await crypto.subtle.decrypt({ name: 'AES-GCM', iv: box.iv, additionalData: bytes(id) }, who.key, box.data) : null;
	} catch {
		return null; // another key wrote it, or storage is blocked
	}
}
async function drop(name: string, who = me): Promise<void> {
	const id = who && `${who.name}|${name}`;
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

export async function getPhoto(path: string, who = me): Promise<{ data: ArrayBuffer; type: string } | null> {
	const data = await read(PHOTO + path, who);
	if (!data || !who) return null;
	const id = `${who.name}|${PHOTO}${path}`;
	const meta = await tx<Meta | undefined>(['meta'], 'readonly', (t) => t.objectStore('meta').get(id)).catch(() => undefined);
	return { data, type: meta?.type || 'image/jpeg' };
}
export async function setPhoto(path: string, data: ArrayBuffer, type: string, limit = PHOTO_LIMIT, who = me): Promise<void> {
	await put(PHOTO + path, data, data.byteLength, type, who);
	const all = await photos(who);
	let total = all.reduce((s, p) => s + p.size, 0);
	for (const p of all.sort((a, b) => a.at - b.at)) {
		if (total <= limit) break;
		await drop(PHOTO + p.path, who);
		total -= p.size;
	}
}
export const dropPhoto = (path: string, who = me) => drop(PHOTO + path, who);

/** The photos of this user that are here. */
export async function photos(who = me): Promise<(Meta & { path: string })[]> {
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

// ---- photos that wait for the server --------------------------------------------

export type Waiting = { id: string; name: string; type: string; lastModified: number; linkTo?: string };

/** Keep a photo until the server has it. False when this device could not save it. Its name is encrypted too. */
export async function keepOut(file: File, linkTo?: string): Promise<boolean> {
	if (!me) return false;
	const id = `${Date.now().toString(36)}-${crypto.randomUUID()}`;
	return write(id, file, { id, name: file.name, type: file.type, lastModified: file.lastModified, linkTo });
}
async function write(id: string, file: File, about: Waiting): Promise<boolean> {
	const head = bytes(JSON.stringify(about));
	const photo = new Uint8Array(await file.arrayBuffer());
	const all = new Uint8Array(4 + head.length + photo.length);
	new DataView(all.buffer).setUint32(0, head.length);
	all.set(head, 4);
	all.set(photo, 4 + head.length);
	await put(OUT + id, all, all.length);
	// `put` is silent on a full disk: only what can be read again is kept.
	return (await read(OUT + id))?.byteLength === all.length;
}
export async function outOf(id: string): Promise<{ about: Waiting; file: File } | null> {
	const b = await read(OUT + id);
	if (!b || b.byteLength < 4) return null;
	try {
		const n = new DataView(b).getUint32(0);
		const about = JSON.parse(new TextDecoder().decode(b.slice(4, 4 + n))) as Waiting;
		return { about, file: new File([b.slice(4 + n)], about.name, { type: about.type, lastModified: about.lastModified }) };
	} catch {
		return null;
	}
}
export async function dropOut(id: string, who = me): Promise<void> {
	if (!who) return;
	await tx(['boxes', 'meta'], 'readwrite', (t) => {
		for (const s of ['boxes', 'meta']) for (const n of [OUT, FIRST]) t.objectStore(s).delete(`${who.name}|${n}${id}`);
	}).catch(() => undefined);
}
/** One at a time over all tabs of this device: sending, linking and removing a waiting photo. */
export const alone = <T>(run: () => Promise<T>): Promise<T> => (globalThis.navigator?.locks ? (navigator.locks.request('pw-out', run) as Promise<T>) : (line = line.then(run, run)) as Promise<T>);
let line: Promise<unknown> = Promise.resolve();
/** Photos and splits that wait under an older password. */
const olds = async (who = me): Promise<string[]> => (who ? await keys(who.name, OLD).catch(() => []) : []);
/** The bills among them: a split goes with its photo, and counts only when it has none here. */
export async function oldIds(who = me): Promise<string[]> {
	const all = await olds(who);
	const photos = all.filter((id) => id.startsWith(OLD + OUT));
	return photos.length ? photos : all;
}
/** Open them with the password from before. False: it is not that one. */
export async function openOld(password: string): Promise<boolean> {
	const at = me;
	const u = at && (await getUser(at.name).catch(() => undefined));
	if (!at || !u) return false;
	let some = false;
	for (const w of u.old ?? []) {
		const raw = await unwrapKey(w, password, at.name);
		if (!raw) continue;
		const key = await usable(raw);
		for (const id of await olds(at)) {
			const name = id.slice(OLD.length);
			const box = await tx<Box | undefined>(['boxes'], 'readonly', (t) => t.objectStore('boxes').get(`${at.name}|${id}`));
			const b = box && (await crypto.subtle.decrypt({ name: 'AES-GCM', iv: box.iv, additionalData: bytes(`${at.name}|${name}`) }, key, box.data).catch(() => null));
			if (!b) continue;
			await put(name, b, b.byteLength, '', at);
			// A full disk: the old one stays.
			if ((await read(name, at))?.byteLength !== b.byteLength) continue;
			await drop(id, at);
			some = true;
		}
	}
	if (some && !(await olds(at)).length) await dropOld();
	return some;
}
/** Give them up. */
export async function dropOld(): Promise<void> {
	const at = me;
	if (!at) return;
	for (const id of await olds(at)) await drop(id, at);
	const u = await getUser(at.name);
	if (u?.old) {
		delete u.old;
		await tx(['users'], 'readwrite', (t) => void t.objectStore('users').put(u, u.name));
	}
}
/** The payment that the user picked for a waiting photo; '' takes it off. The server links it when the photo goes up. */
export async function linkOut(id: string, txn: string): Promise<boolean> {
	const p = await outOf(id);
	if (!p) return false;
	await write(id, p.file, { ...p.about, linkTo: txn || undefined });
	// `put` is silent on a full disk: the old one is there then.
	return ((await outOf(id))?.about.linkTo ?? '') === txn;
}
/** What this device read on a waiting photo (lib/read): a first look, encrypted like the photo. */
export const getFirst = (id: string) => getSaved(FIRST + id);
export function setFirst(id: string, value: string): Promise<void> {
	const b = bytes(value);
	return put(FIRST + id, b, b.length, '', me, OUT + id);
}
export const getSplit = (id: string) => getSaved(SPLIT + id);
/** False: this device has no room for it. */
export async function setSplit(id: string, value: string): Promise<boolean> {
	await setSaved(SPLIT + id, value);
	return (await getSplit(id)) === value;
}
export const dropSplit = (id: string) => drop(SPLIT + id);
export const splitIds = () => idsOf(SPLIT);
async function idsOf(kind: string, who = me): Promise<string[]> {
	if (!who) return [];
	const keys = await tx<IDBValidKey[]>(['meta'], 'readonly', (t) => t.objectStore('meta').getAllKeys(mine(who.name, kind))).catch(() => undefined);
	return (keys ?? []).map((k) => String(k).slice(who.name.length + 1 + kind.length)).sort();
}
/** The ids of the waiting photos, the oldest first. */
export async function outIds(who = me): Promise<string[]> {
	return idsOf(OUT, who);
}
