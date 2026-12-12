// Small fetch wrapper for /api/v1. Sends the CSRF header on writes and reports
// 401 (log in again) and 423 (vault locked) to the layout.

export class ApiError extends Error {
	constructor(
		public status: number,
		public code: string,
		message: string,
		public detail?: unknown
	) {
		super(message);
	}
}

let csrf = '';
export function setCsrf(token: string) {
	csrf = token;
}

type Handlers = { unauthenticated: () => void; locked: () => void };
let handlers: Handlers = { unauthenticated: () => {}, locked: () => {} };
export function onApiEvents(h: Handlers) {
	handlers = h;
}

// eslint-disable-next-line @typescript-eslint/no-explicit-any
export async function api<T = any>(
	path: string,
	opts: { method?: string; body?: unknown; quiet?: boolean } = {}
): Promise<T> {
	const method = opts.method ?? (opts.body !== undefined ? 'POST' : 'GET');
	const headers: Record<string, string> = {};
	if (opts.body !== undefined) headers['content-type'] = 'application/json';
	if (method !== 'GET') headers['x-pw-csrf'] = csrf;
	const res = await fetch('/api/v1' + path, {
		method,
		headers,
		credentials: 'same-origin',
		body: opts.body !== undefined ? JSON.stringify(opts.body) : undefined
	});
	const data = await res.json().catch(() => ({}));
	if (!res.ok) {
		const text = res.status === 423 ? 'Unlock the vault to see this.' : (data.message ?? res.statusText);
		const e = new ApiError(res.status, data.error ?? 'error', text, data.detail);
		if (!opts.quiet) {
			if (e.status === 423) handlers.locked();
			else if (e.status === 401 && e.code === 'unauthenticated') handlers.unauthenticated();
		}
		throw e;
	}
	return data as T;
}

/** A random id. crypto.randomUUID needs HTTPS; getRandomValues works on plain HTTP too. */
export function newId(): string {
	const b = new Uint8Array(16);
	crypto.getRandomValues(b);
	return Array.from(b, (x) => x.toString(16).padStart(2, '0')).join('');
}

export type CommandResult = { result: unknown; replayed: boolean; seq: number };

/** Send one command. Each call gets a new cmd_id, so a retry of the same call is safe. */
export function command(name: string, args: unknown, cmdId = newId()): Promise<CommandResult & { cmd_id: string }> {
	return api<CommandResult>('/commands', { body: { cmd_id: cmdId, name, args } }).then((r) => ({
		...r,
		cmd_id: cmdId
	}));
}

export function message(e: unknown): string {
	return e instanceof Error ? e.message : String(e);
}

/** Send a file as the raw request body (bill photos). */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export async function upload<T = any>(path: string, body: Blob): Promise<T> {
	const res = await fetch('/api/v1' + path, {
		method: 'POST',
		headers: { 'x-pw-csrf': csrf, 'content-type': body.type || 'application/octet-stream' },
		credentials: 'same-origin',
		body
	});
	const data = await res.json().catch(() => ({}));
	if (!res.ok) {
		const text = res.status === 423 ? 'Unlock the vault to see this.' : (data.message ?? res.statusText);
		const e = new ApiError(res.status, data.error ?? 'error', text, data.detail);
		if (e.status === 423) handlers.locked();
		else if (e.status === 401 && e.code === 'unauthenticated') handlers.unauthenticated();
		throw e;
	}
	return data as T;
}
