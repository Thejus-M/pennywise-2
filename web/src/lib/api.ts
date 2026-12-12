// Thin client for the pennywise server.

export class ApiError extends Error {
	constructor(
		public status: number,
		message: string
	) {
		super(message);
	}
}

async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
	const res = await fetch(`/api${path}`, {
		method,
		headers: body === undefined ? undefined : { 'content-type': 'application/json' },
		body: body === undefined ? undefined : JSON.stringify(body),
		credentials: 'same-origin'
	});
	if (!res.ok) {
		let msg = res.statusText;
		try {
			msg = (await res.json()).error ?? msg;
		} catch {
			/* no JSON body */
		}
		if (res.status === 401) onUnauthorized?.();
		throw new ApiError(res.status, msg);
	}
	return res.json() as Promise<T>;
}

export let onUnauthorized: (() => void) | undefined;
export function setUnauthorizedHandler(fn: () => void) {
	onUnauthorized = fn;
}

export const api = {
	get: <T>(p: string) => call<T>('GET', p),
	post: <T>(p: string, body: unknown = {}) => call<T>('POST', p, body),
	del: <T>(p: string) => call<T>('DELETE', p)
};

/** GET /api/snapshot with an ETag. Returns null when unchanged (304). */
export async function getSnapshot(etag: string | null, part?: 'summary'): Promise<{ text: string; etag: string } | null> {
	const res = await fetch(part ? `/api/snapshot?part=${part}` : '/api/snapshot', {
		headers: etag ? { 'if-none-match': etag } : {},
		credentials: 'same-origin'
	});
	if (res.status === 304) return null;
	if (res.status === 401) {
		onUnauthorized?.();
		throw new ApiError(401, 'log in first');
	}
	if (!res.ok) {
		let msg = res.statusText;
		try {
			msg = (await res.json()).error ?? msg;
		} catch {
			/* empty */
		}
		throw new ApiError(res.status, msg);
	}
	return { text: await res.text(), etag: res.headers.get('etag') ?? '' };
}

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
