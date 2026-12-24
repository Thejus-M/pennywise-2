// Small settings of this browser. Never money, names or keys: that is device.ts.

/** Reads a small value from localStorage; never throws. */
export function load(key: string): string | null {
	try {
		return localStorage.getItem(key);
	} catch {
		return null;
	}
}
export function save(key: string, value: string | null) {
	try {
		if (value === null) localStorage.removeItem(key);
		else localStorage.setItem(key, value);
	} catch {
		/* storage full or blocked: the app works without it */
	}
}
