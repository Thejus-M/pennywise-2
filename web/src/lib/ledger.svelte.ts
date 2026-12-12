// Shared ledger state: accounts and categories (for pickers and names), the live
// change feed, the Add sheet, the payment sheet, and the undo toast.

import { api, command, message } from './api.ts';

export type Account = {
	id: string;
	name: string;
	kind: string;
	class: 'asset' | 'liability';
	tracking: string;
	purpose: string;
	institution: string | null;
	last4: string | null;
	network: string | null;
	opening_minor: number;
	opening_date: string;
	min_balance_minor: number | null;
	archived: boolean;
	balance_minor: number;
	last_txn_on: string | null;
	reading_minor: number | null;
	reading_on: string | null;
	/** Ledger balance on reading_on minus the bank's reading; never auto-corrected. */
	gap_minor: number | null;
	card: { limit_minor: number | null; statement_day: number | null; due_day: number | null } | null;
	updated_at: string;
	lock: { up_to: string; balance_minor: number; now_minor: number; at: string } | null;
};

/** Health of an account a bank feeds (store `held::AccountHealth`). */
export type Health = {
	account_id: string;
	fetched_at: string | null;
	chain_break_on: string | null;
	held: number;
};

export type Category = {
	id: string;
	key: string | null;
	parent_id: string | null;
	name: string;
	flow: string;
	nature: string | null;
	fixity: string | null;
	group: string;
	color: string | null;
	archived: boolean;
	icon: string | null;
};

export type TxnRow = {
	id: string;
	account_id: string;
	booked_on: string;
	amount_minor: number;
	text: string;
	status: string;
	origin: string;
	category_id: string | null;
	flow: string | null;
	cat_source: string | null;
	split_lines: number;
	note: string | null;
	to_review: boolean;
	transfer: { id: string; kind: string; state: 'linked' | 'suggested'; certainty: number; peer_account_id: string | null } | null;
	refund: 'linked' | 'suggested' | 'pending' | 'refunded' | null;
	dup: boolean;
	payee: string | null;
	/** What the row shows: a payee name the user set, else the narration's counterparty. */
	name: string | null;
	/** The payer's own remark from the narration ('' when none). */
	remark: string;
	/** How the money moved: upi, neft, card_pos, ... */
	rail: string;
	/** For a payment split with people: my part's category. */
	my_category_id: string | null;
	/** People it is split with. */
	people: string[];
	/** Its payee has a live recurring series. */
	recurring: boolean;
	/** Bills linked or suggested for it. */
	bills: number;
	locked: boolean;
};

export const ledger = $state({
	accounts: [] as Account[],
	health: [] as Health[],
	/** Days after which a bank's data counts as old (setting `stale_after_days`). */
	staleDays: 3,
	categories: [] as Category[],
	seq: 0,
	live: false,
	/** The Add sheet. */
	/** The open payment sheet. */
	openTxn: null as string | null,
	toast: null as { text: string; undo?: string } | null
});

export async function loadRefs() {
	const [a, c, s] = await Promise.all([api('/views/accounts'), api('/views/categories'), api('/views/settings')]);
	ledger.accounts = a.accounts;
	ledger.health = a.health ?? [];
	ledger.categories = c.categories;
	const days = Number(s.settings?.stale_after_days);
	ledger.staleDays = Number.isFinite(days) && days > 0 ? days : 3;
}

export function accountName(id: string): string {
	return ledger.accounts.find((a) => a.id === id)?.name ?? '';
}

export function category(id: string | null | undefined): Category | undefined {
	return id ? ledger.categories.find((c) => c.id === id) : undefined;
}

/** "Groceries · Vegetables & fruits", or the top-level name. */
export function categoryLabel(id: string | null | undefined): string {
	const c = category(id);
	if (!c) return '';
	const p = category(c.parent_id);
	return p ? `${p.name} · ${c.name}` : c.name;
}

export function categoryColor(id: string | null | undefined): string | null {
	const c = category(id);
	return c?.color ?? category(c?.parent_id)?.color ?? null;
}

export type Freshness = { level: 'ok' | 'stale' | 'gap'; text: string };

/**
 * The freshness dot (DESIGN.md §6): red when the bank's balance does not match
 * or a line looks missing, amber when the data is old, green otherwise. Null
 * for accounts no bank feeds.
 */
export function freshness(accountId: string): Freshness | null {
	const h = ledger.health.find((x) => x.account_id === accountId);
	if (!h) return null;
	const a = ledger.accounts.find((x) => x.id === accountId);
	if (a?.gap_minor) return { level: 'gap', text: 'The bank balance does not match' };
	if (h.chain_break_on) return { level: 'gap', text: 'A bank line may be missing' };
	if (!h.fetched_at) return { level: 'stale', text: 'Not fetched yet' };
	const days = (Date.now() - new Date(h.fetched_at).getTime()) / 86_400_000;
	if (days > ledger.staleDays) return { level: 'stale', text: `Fetched ${Math.floor(days)} days ago` };
	return { level: 'ok', text: 'Up to date' };
}

export function heldCount(): number {
	return ledger.health.reduce((n, h) => n + h.held, 0);
}

// ------------------------------------------------------------------ live feed

let source: EventSource | null = null;
let retry: ReturnType<typeof setTimeout> | null = null;

/** One feed for the whole app: the server sends sequence numbers only. */
export function startLive() {
	if (source) return;
	source = new EventSource('/api/v1/changes');
	source.addEventListener('seq', (ev) => {
		const n = Number((ev as MessageEvent).data);
		if (n !== ledger.seq) {
			ledger.seq = n;
			loadRefs().catch(() => {});
		}
		ledger.live = true;
	});
	source.onerror = () => {
		ledger.live = false;
		source?.close();
		source = null;
		// An EventSource hides the status: ask once, so a locked vault (423,
		// after a server restart) opens the unlock sheet instead of retrying.
		api('/jobs/current').catch(() => {});
		retry = setTimeout(startLive, 5000);
	};
}

export function stopLive() {
	if (retry) clearTimeout(retry);
	retry = null;
	source?.close();
	source = null;
	ledger.live = false;
}

// ------------------------------------------------------------------ commands

let toastTimer: ReturnType<typeof setTimeout> | null = null;

export function toast(text: string, undo?: string) {
	ledger.toast = { text, undo };
	if (toastTimer) clearTimeout(toastTimer);
	toastTimer = setTimeout(() => (ledger.toast = null), 6000);
}

/** Run a command and show a toast with Undo. Throws a readable message. */
export async function run(name: string, args: unknown, done?: string) {
	try {
		const r = await command(name, args);
		if (done) toast(done, name === 'undo' ? undefined : r.cmd_id);
		return r;
	} catch (e) {
		throw new Error(message(e));
	}
}

export async function undo(cmdId: string) {
	await run('undo', { target: cmdId }, 'Undone');
}
