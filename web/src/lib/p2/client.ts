// The Pennywise 2 server's API (/api/v1). The Pennywise 1 screens never call
// this directly: they call the old /api paths, and bridge.ts turns those into
// these calls. Keeps the CSRF token and sends it on every write.

/* eslint-disable @typescript-eslint/no-explicit-any */

export class P2Error extends Error {
	constructor(
		public status: number,
		public code: string,
		message: string
	) {
		super(message);
	}
}

let csrf = '';
export function setCsrf(token: string) {
	csrf = token || '';
}

/** The fetch the bridge uses for the real server. The preview swaps in the demo server (mock.ts). */
export let transport: (url: string, init: RequestInit) => Promise<Response> = (url, init) =>
	(globalThis as any).__pwRealFetch ? (globalThis as any).__pwRealFetch(url, init) : fetch(url, init);
export function setTransport(t: typeof transport) {
	transport = t;
}

/** Nothing answered, or only the proxy in front of a server that is down. */
export const noAnswer = (status?: number) => status !== undefined && [0, 502, 503, 504].includes(status);
/** The server says that this browser has no session (a wrong password has another code). */
let noSession: () => void = () => undefined;
export const onNoSession = (f: () => void) => (noSession = f);

/** A PC out of reach often hangs and does not fail: no read waits longer than this. */
export const READ_WAIT = 20_000;

/** An older browser cannot join two signals: the time limit alone then. */
const either = (a?: AbortSignal, b?: AbortSignal) => (a && b && 'any' in AbortSignal ? AbortSignal.any([a, b]) : (a ?? b));

export async function p2<T = any>(path: string, opts: { method?: string; body?: unknown; raw?: Blob; timeout?: number; /** Stops the question: its answer is not needed any more. */ signal?: AbortSignal; /** Also when the page closes now. */ keepalive?: boolean; /** More headers. */ headers?: Record<string, string> } = {}): Promise<T> {
	const method = opts.method ?? (opts.body !== undefined || opts.raw ? 'POST' : 'GET');
	const headers: Record<string, string> = { ...opts.headers };
	if (opts.body !== undefined) headers['content-type'] = 'application/json';
	if (opts.raw) headers['content-type'] = opts.raw.type || 'application/octet-stream';
	if (method !== 'GET') headers['x-pw-csrf'] = csrf;
	const wait = opts.timeout ?? (method === 'GET' ? READ_WAIT : 0);
	const res = await transport('/api/v1' + path, {
		method,
		headers,
		credentials: 'same-origin',
		...(opts.keepalive ? { keepalive: true } : {}),
		...(wait || opts.signal ? { signal: either(wait ? AbortSignal.timeout(wait) : undefined, opts.signal) } : {}),
		body: opts.raw ?? (opts.body !== undefined ? JSON.stringify(opts.body) : undefined)
	});
	// A read whose answer was cut on the way is no answer: an empty one would look like lost data, and a
	// write sends whole maps back. A write whose answer was cut may be saved: that is no error here.
	const data = await res.json().catch((e) => {
		if (res.ok && method === 'GET') throw e;
		return {};
	});
	if (!res.ok) {
		if (data.error === 'unauthenticated') noSession();
		const text = res.status === 423 ? 'Unlock the vault first.' : (data.message ?? res.statusText);
		throw new P2Error(res.status, data.error ?? 'error', text);
	}
	return data as T;
}

export function newId(): string {
	const b = new Uint8Array(16);
	crypto.getRandomValues(b);
	return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
}

/** One Pennywise 2 command (see crates/store/src/cmd.rs, CLIENT_COMMANDS). */
export function command(name: string, args: unknown) {
	return p2('/commands', { body: { cmd_id: newId(), name, args } });
}

/** A command whose id the caller keeps (to undo it later with `undo`). */
export async function commandWithId(name: string, args: unknown): Promise<string> {
	const cmd_id = newId();
	await p2('/commands', { body: { cmd_id, name, args } });
	return cmd_id;
}

/** A command with its id and its result (the id of a row it made). */
export async function commandResult(name: string, args: unknown): Promise<{ cmd: string; result: any }> {
	const cmd = newId();
	const r = await p2('/commands', { body: { cmd_id: cmd, name, args } });
	return { cmd, result: r?.result };
}

/** A command with its id and what the server says that it did. */
export async function commandDone(name: string, args: unknown): Promise<{ cmd: string; payments?: number }> {
	const cmd = newId();
	const r = await p2('/commands', { body: { cmd_id: cmd, name, args } });
	return { cmd, payments: r?.result?.payments };
}
