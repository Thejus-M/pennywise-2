// Thin client for the server. The screens use Pennywise 1's paths; the
// bridge (p2/bridge.ts) answers them from the Pennywise 2 server.

import { handle, snapshotText, BridgeError } from './p2/bridge.ts';

export class ApiError extends Error {
	constructor(
		public status: number,
		message: string
	) {
		super(message);
	}
}

async function call<T>(method: string, path: string, body?: unknown): Promise<T> {
	try {
		return (await handle(method, path, body)) as T;
	} catch (e) {
		const status = e instanceof BridgeError ? e.status : 0;
		if (status === 401) onUnauthorized?.();
		throw new ApiError(status, (e as Error).message);
	}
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

/** Pennywise 1's GET /api/snapshot with an ETag. Returns null when unchanged. */
export async function getSnapshot(etag: string | null, _part?: 'summary'): Promise<{ text: string; etag: string } | null> {
	try {
		return await snapshotText(etag);
	} catch (e) {
		const status = e instanceof BridgeError ? e.status : 0;
		if (status === 401) onUnauthorized?.();
		if (status === 0) throw e; // offline
		throw new ApiError(status, (e as Error).message);
	}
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
