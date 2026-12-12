// The bank fetch that is running, shared by every page: the Banks page starts
// it, and FetchDock (in the layout) shows it on every page, full or minimised,
// so the owner can scan, type an OTP or watch it while looking at payments.
import { api } from './api.ts';
import { buzz } from './haptics.ts';
import { ledger } from './ledger.svelte.ts';

export type Need = {
	kind: string;
	digits?: number;
	hint?: string;
	png_b64?: string;
	prompt?: string | null;
	url?: string | null;
	expires_at?: string;
};
export type Job = {
	id: string;
	connector_id: string;
	status: 'running' | 'need_otp' | 'need_input' | 'qr' | 'saving' | 'done' | 'failed' | 'cancelled';
	progress: string[];
	need: Need | null;
	result: { added: number; matched: number; held: number; lines: number } | null;
	error: string | null;
	/** Live pictures of the bank's page so far; the latest is at /jobs/current/screen. */
	screen_seq?: number;
	warnings?: string[];
};
type BankRow = { id: string; bank: string; label: string };

export const fetchJob = $state({
	job: null as Job | null,
	/** The bank of the job, for its name and mark. */
	bank: '' as string,
	label: '' as string,
	/** full: the whole panel; mini: a small bar; hidden: closed by the owner. */
	view: 'hidden' as 'full' | 'mini' | 'hidden',
	error: '' as string
});

export const finished = (j: Job | null) => !j || ['done', 'failed', 'cancelled'].includes(j.status);
export const needsYou = (j: Job | null) => !!j && ['need_otp', 'need_input', 'qr'].includes(j.status);

let timer: ReturnType<typeof setTimeout> | undefined;
const listeners = new Set<() => void>();
/** Called when a fetch ends (the Banks page reloads its list). */
export function onFetchEnd(f: () => void) {
	listeners.add(f);
	return () => listeners.delete(f);
}

async function nameOf(connectorId: string) {
	try {
		const r = await api<{ banks: BankRow[] }>('/views/banks', { quiet: true });
		const b = r.banks.find((x) => x.id === connectorId);
		if (b) {
			fetchJob.bank = b.bank;
			fetchJob.label = b.label;
		}
	} catch {
		/* the name is only for show */
	}
}

function set(j: Job | null) {
	const was = fetchJob.job;
	fetchJob.job = j;
	if (j && was?.connector_id !== j.connector_id) nameOf(j.connector_id);
	if (was?.status !== j?.status && j) {
		if (j.status === 'done') buzz('success');
		else if (j.status === 'failed') buzz('warn');
		else if (needsYou(j)) {
			buzz('select');
			// The bank waits for the owner: show it, wherever they are.
			fetchJob.view = 'full';
		}
		if (finished(j) && was && !finished(was)) {
			ledger.seq++;
			listeners.forEach((f) => f());
		}
	}
}

function poll() {
	clearTimeout(timer);
	timer = setTimeout(async () => {
		try {
			const r = await api<{ job: Job | null }>('/jobs/current', { quiet: true });
			set(r.job);
		} catch {
			/* try again */
		}
		if (!finished(fetchJob.job)) poll();
	}, 700);
}

/** At start and after an unlock: pick up a fetch that is already running. */
export async function resumeFetch() {
	try {
		const r = await api<{ job: Job | null }>('/jobs/current', { quiet: true });
		if (r.job && !finished(r.job)) {
			set(r.job);
			if (fetchJob.view === 'hidden') fetchJob.view = 'mini';
			poll();
		}
	} catch {
		/* signed out or locked */
	}
}

/** `full`: read all the history the bank shows again, not only what is new. */
export async function startFetch(connectorId: string, full = false) {
	fetchJob.error = '';
	const r = await api<{ job: Job }>(`/banks/${connectorId}/fetch${full ? '?full=true' : ''}`, { body: {} });
	set(r.job);
	fetchJob.view = 'full';
	poll();
}

export async function answerFetch(value: string) {
	set((await api<{ job: Job }>('/jobs/current/answer', { body: { value } })).job);
	poll();
}

export async function cancelFetch() {
	set((await api<{ job: Job }>('/jobs/current/cancel', { body: {} })).job);
}

export function showFetch() {
	if (fetchJob.job) fetchJob.view = 'full';
}

export function stopFetchPolling() {
	clearTimeout(timer);
}
