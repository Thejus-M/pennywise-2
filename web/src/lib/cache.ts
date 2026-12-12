// A small key-value cache for big values (the snapshot) in IndexedDB, with
// localStorage as the fallback. localStorage holds about 5 MB, and a large
// snapshot silently stopped being saved there. Every call is safe: when
// storage is blocked or full, reads give null and writes do nothing.

const DB = 'penniwise';
const STORE = 'kv';

let dbp: Promise<IDBDatabase | null> | null = null;
function open(): Promise<IDBDatabase | null> {
	if (dbp) return dbp;
	dbp = new Promise((resolve) => {
		try {
			if (typeof indexedDB === 'undefined') return resolve(null);
			const req = indexedDB.open(DB, 1);
			req.onupgradeneeded = () => req.result.createObjectStore(STORE);
			req.onsuccess = () => resolve(req.result);
			req.onerror = () => resolve(null);
			req.onblocked = () => resolve(null);
		} catch {
			resolve(null);
		}
	});
	return dbp;
}

function lsGet(key: string): string | null {
	try {
		return localStorage.getItem(key);
	} catch {
		return null;
	}
}
function lsSet(key: string, value: string | null) {
	try {
		if (value === null) localStorage.removeItem(key);
		else localStorage.setItem(key, value);
	} catch {
		/* full or blocked */
	}
}

export async function cacheGet(key: string): Promise<string | null> {
	const db = await open();
	if (!db) return lsGet(key);
	const v = await new Promise<string | null>((resolve) => {
		try {
			const req = db.transaction(STORE, 'readonly').objectStore(STORE).get(key);
			req.onsuccess = () => resolve(typeof req.result === 'string' ? req.result : null);
			req.onerror = () => resolve(null);
		} catch {
			resolve(null);
		}
	});
	// A value saved by an older version, before IndexedDB.
	return v ?? lsGet(key);
}

export async function cacheSet(key: string, value: string | null): Promise<void> {
	const db = await open();
	if (!db) return lsSet(key, value);
	await new Promise<void>((resolve) => {
		try {
			const tx = db.transaction(STORE, 'readwrite');
			const s = tx.objectStore(STORE);
			if (value === null) s.delete(key);
			else s.put(value, key);
			tx.oncomplete = () => resolve();
			tx.onerror = () => resolve();
			tx.onabort = () => resolve();
		} catch {
			resolve();
		}
	});
	lsSet(key, null); // the big copy now lives in IndexedDB
}
