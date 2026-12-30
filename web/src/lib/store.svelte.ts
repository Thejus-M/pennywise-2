// App state: the snapshot, the values worked out from it (with the widget's
// own Model.js), optimistic edits, the write queue and the live events.

import { buzz, buzzResult } from './motion.ts';
import { money } from './format.ts';
import { guessIcon, hasIcon } from './p2/catIcons.ts';
import * as M from '#lib/model/widget.js';
import { api, getSnapshot, load, onUnauthorized, save, ApiError } from '#lib/api.ts';
import { moreChips, moreFilter, removeMore } from '#lib/more-filters.ts';
import { type Fetching, BridgeEvents, invalidate, uploadBill, billPhoto, smallPhoto, turnBillPhoto, billLive, findBillCategories, rereadBill, cropBill, mergeCopies, findTransfers } from '#lib/p2/bridge.ts';
import { answered, answerText, type Answer, type Delivery, type Target } from './receipts/delivery.ts';
import { kindOf, mainBill, needsLink, type KindId } from './receipts/kinds.ts';
import { billPatch, patchedReceipt, type BillOp } from './receipts/bill-patch.ts';
import { dataAge, freshness, periodSummary, type Freshness } from '#lib/insights.ts';
import type { Vehicle } from '#lib/vehicles/vehicles.ts';
import { command as p2Command, p2 } from '#lib/p2/client.ts';
import { csvFileName, download, toCsv } from '#lib/csv.ts';
import * as device from '#lib/device.ts';
import { isPdf } from '#lib/pdf.ts';
import { looks } from '#lib/read/looks.svelte.ts';
import { splits } from '#lib/read/splits.svelte.ts';
import { limitTotal } from '#lib/bills/pools.ts';
import { filterByPicks, togglePick, type Pick } from '#lib/categories.ts';

type Any = any; // eslint-disable-line @typescript-eslint/no-explicit-any

export type Want = 'name' | 'note' | 'category';
export type Toast = { id: number; text: string; tone?: 'debit' | 'credit' | ''; retry?: () => void; undo?: () => void; key?: string };

// Names of what device.ts keeps, encrypted.
const SNAP_KEY = 'snapshot';
const FILTER_KEY = 'filter';
const PENDING_KEY = 'pendingLinks';

/** The snapshot's keys that come from each part (`failed` names parts). */
const PART_KEYS: Record<string, string[]> = {
	cards: ['cardOverviews', 'bills'],
	bills: ['receipts', 'receiptCategories', 'sameOrder', 'deliveries'],
	people: ['people', 'contacts', 'groups'],
	trips: ['trips', 'tripNever'],
	vehicles: ['vehicles'],
	recurring: ['recurring', 'recurringFound'],
	goods: ['goods']
};

/** The stages of a fetch that is over. */
const ENDED = ['done', 'error', 'cancelled'];

class Store {
	snap = $state.raw<Any>(null);
	etag: string | null = null;
	loading = $state(true);
	/** The server could not be reached; data is from the cache. */
	offline = $state(false);
	/** A refresh is on its way (the "updating…" line). */
	refreshing = $state(false);
	/** Only the recent summary is in; the full list is still coming. */
	partial = $state(false);
	/** The last refresh failed (RECENT · NOT REFRESHED). */
	refreshError = $state('');
	cachedAt = $state('');
	today = $state(M.todayIso());
	/** The clock, moved once a minute, so "4h ago" texts age on every page alike (QA R2-14). */
	now = $state(Date.now());
	toasts = $state.raw<Toast[]>([]);
	developer = $state(false);
	modules = $state.raw<Record<string, boolean>>({});

	filter = $state.raw<Any>(M.defaultFilter());
	selectionMode = $state(false);
	selected = $state.raw<Record<string, boolean>>({});
	openId = $state<string | null>(null);
	/** The bill open in the full-screen viewer (BillViewer), or null. */
	viewerId = $state<string | null>(null);
	/** The bills the viewer steps through (the list it was opened from), or [] for all. */
	viewerList = $state.raw<string[]>([]);
	/** The viewer as a small card in the corner. */
	viewerMin = $state(false);
	openViewer(id: string, list: string[] = []) {
		this.viewerId = id;
		this.viewerList = list;
		this.viewerMin = false;
	}
	closeViewer() {
		this.viewerId = null;
		this.viewerMin = false;
	}
	/** What the panel of `id` puts the focus in as soon as it is drawn; the panel clears it. */
	want = $state.raw<{ id: string; what: Want } | null>(null);
	/** "From the bank" is open in the panel of this payment. */
	infoId = $state<string | null>(null);
	/** The list scrolls to this payment and lights it up; the list clears it. */
	jumpId = $state<string | null>(null);
	/** App layout (≥ 900px): navigation rail, dashboard, side panels. */
	wide = $state(false);
	/** A page of the app was open before this one, so Back stays in the app. */
	navigated = $state(false);
	/** Category filter (Transactions page, Home category links). */
	picks = $state.raw<Pick[]>([]);
	/** The first pick (callers that set one category use these two). */
	get category(): string {
		return this.picks[0]?.c ?? '';
	}
	set category(v: string) {
		this.picks = v ? [{ c: v, s: '' }] : [];
	}
	/** Subcategory of the first pick ('' = every subcategory). */
	get subcategory(): string {
		return this.picks[0]?.s ?? '';
	}
	set subcategory(v: string) {
		if (this.picks[0]) this.picks = [{ ...this.picks[0], s: v }, ...this.picks.slice(1)];
	}
	/** Sets the category filter to one category; a new category clears the subcategory. */
	pickCategory(cat: string, sub = '') {
		this.picks = cat ? [{ c: cat, s: sub }] : [];
	}
	/** Adds or removes one category (or subcategory) in the multi-pick filter. */
	togglePick(cat: string, sub = '') {
		this.picks = togglePick(this.picks, cat, sub);
	}
	/** The month the Home dashboard shows (YYYY-MM). */
	homeMonth = $state(M.todayIso().slice(0, 7));

	banks = $state.raw<Any[]>([]);
	/** The fetches of this round: one row for each bank, in the order they started. */
	fetches = $state.raw<Fetching[]>([]);
	/** The last word of each bank's fetch, also of an older one. */
	fetchStatus = $state.raw<Record<string, Any>>({});
	readonly fetchingNow = $derived(this.fetches.filter((f) => !ENDED.includes(f.stage)));
	readonly anyFetching = $derived(this.fetchingNow.length > 0);
	/** The dock with the fetches: open to its rows, or one line. `dockShut`: the round that was closed. */
	dockOpen = $state(true);
	dockShut = $state('');
	fetching(bank: string): boolean {
		return this.fetchingNow.some((f) => f.bank === bank);
	}
	jobLines = $state.raw<Record<string, string[]>>({});

	private pendingWrites = 0;
	private lastWriteAt = 0;
	private stale = false;
	private writeNo = 0;
	private toastNo = 0;

	// ---- values worked out from the snapshot ----------------------------

	transactions: Any[] = $derived(this.snap?.transactions ?? []);
	cardOverviews: Record<string, Any> = $derived.by(() => {
		const out: Record<string, Any> = {};
		for (const c of this.snap?.cardOverviews ?? []) if (c?.last4) out[c.last4] = c;
		return out;
	});
	cardList: Any[] = $derived([...(this.snap?.cardOverviews ?? [])].filter(Boolean).sort(M.billOrder));
	bills: Record<string, Any> = $derived(this.snap?.bills ?? {});
	accountNames: Record<string, string> = $derived(this.snap?.accountNames ?? {});
	merchantNames: Record<string, string> = $derived(this.snap?.merchantNames ?? {});
	txnNotes: Record<string, string> = $derived(this.snap?.txnNotes ?? {});
	categories: Any[] = $derived(this.snap?.receiptCategories ?? []);
	balances: Any[] = $derived(this.snap?.balances ?? []);
	lastFetched: Record<string, string> = $derived(this.snap?.lastFetched ?? {});
	/** accountId → { problems, gap, firstDate, bank, key }: payments that do not add up to the bank's figure. */
	balanceChecks: Record<string, Any> = $derived(this.snap?.balanceChecks ?? {});
	/** accountId → the date the account is locked through (Reconcile and lock). */
	locks: Record<string, string> = $derived(this.snap?.locks ?? {});
	/** Hours after which a bank counts as stale (Settings → Appearance). */
	staleHours = $state(Number(load('pw.staleHours')) || 48);

	/** Balance-check problems of every account of one bank. */
	bankProblems(bank: string): number {
		let n = 0;
		for (const c of Object.values(this.balanceChecks)) if (c?.bank === bank) n += c?.problems ?? 0;
		return n;
	}
	/** Added by a fetch in the last half hour? The tag goes away by itself, also on a page left open. */
	isNew(t: Any): boolean {
		return !!t?.addedAt && this.now - t.addedAt < 30 * 60_000;
	}
	/** The freshness dot of one bank (b: a /api/banks entry). */
	freshOf(b: Any): Freshness {
		return freshness(this.lastFetched[b.txdb], this.fetchStatus[b.id]?.stage, this.now, this.staleHours, this.bankProblems(b.txdb) > 0);
	}
	setStaleHours(h: number) {
		this.staleHours = h;
		save('pw.staleHours', String(h));
	}

	/** "Fetched 2h ago", or the bank that waits longest; null before the first fetch. */
	dataAge = $derived(dataAge(this.banks.filter((b: Any) => b.configured).map((b: Any) => ({ label: b.label, at: this.lastFetched[b.txdb] })), this.now, this.staleHours));
	monthSummary = $derived(periodSummary(this.transactions, this.today.slice(0, 7)));
	/** The cards did not load and nothing older is here: no figure, not ₹0. */
	billsUnknown: boolean = $derived(!this.snap || ((this.snap.failed ?? []).includes('cards') && this.cardList.length === 0));
	billsDue: number = $derived(this.cardList.reduce((n, c) => n + M.billsDueTotal([c], { [c.last4]: this.bills[c.accountId] }), 0));
	billsNext: number = $derived(M.billsNextTotal(this.cardList));
	creditTotal: Any = $derived(limitTotal(this.cardList));
	creditPools: Any[] = $derived(this.creditTotal.pools);
	/** Recurring payments past due with no bank row (Cashew's series, dev mode): the Bills badge. */
	recurringLate: number = $derived((this.snap?.recurring ?? []).filter((s: Any) => s.active && s.state === 'late' && s.out !== false).length);
	anyBillDue: boolean = $derived(this.cardList.some((c) => !M.isBillPaid(c, this.bills[c.accountId])));

	/** Bank rank from the order set on the Accounts page (AN7). */
	bankRank(bank: string): number {
		const i = this.banks.findIndex((b) => b.txdb === bank);
		return i === -1 ? 99 : i;
	}
	/** One month of the month bar is on: the frame of the list, not a filter to clear. */
	oneMonth: boolean = $derived(/^\d{4}-\d{2}$/.test(this.filter.month ?? ''));
	accountOptions: Any[] = $derived(
		[...M.accountOptions(this.transactions, this.cardOverviews, this.accountNames)].sort(
			(a: Any, b: Any) => this.bankRank(String(a.bank ?? '').toUpperCase()) - this.bankRank(String(b.bank ?? '').toUpperCase())
		)
	);
	/** Moves a bank up (-1) or down (+1); the order is saved on the server. */
	async moveBank(id: string, delta: number) {
		const list = [...this.banks];
		const i = list.findIndex((b) => b.id === id);
		const j = i + delta;
		if (i === -1 || j < 0 || j >= list.length) return;
		[list[i], list[j]] = [list[j], list[i]];
		this.banks = list;
		try {
			await api.post('/bank-order', { ids: list.map((b) => b.id) });
		} catch (e) {
			this.toast(`Could not save the order: ${(e as Error).message}`, 'debit');
			this.loadBanks();
		}
	}
	/** The filter chips, with the category (it lives outside the filter) as one more chip. */
	filterChips: Any[] = $derived([
		// The search field shows its own words.
		...M.activeFilterChips(this.filter, this.accountOptions).filter((c: Any) => c.id !== 'q' && !(c.id === 'month' && this.oneMonth)),
		...moreChips(this.filter),
		...this.picks.map((p, i) => ({ id: 'cat:' + i, label: p.c + (p.s ? ' › ' + p.s : '') }))
	]);
	/** Active parts besides the search text (the Filter button's count). */
	filterCount: number = $derived(M.countActive(this.filter) + moreChips(this.filter).length - (this.oneMonth ? 1 : 0) + this.picks.length);
	/** "All" was picked: the list does not go back to one month by itself. */
	everyMonth = $state(false);
	private monthBeforeSearch = '';
	pickMonth(m: string) {
		this.everyMonth = !m;
		this.monthBeforeSearch = '';
		this.filter = M.filterWithPart(M.filterWithPeriod(this.filter, '', ''), 'month', m);
		this.saveFilter();
	}
	/** The list opens with one month: the one of the open payment, else the newest. */
	frameMonth() {
		const f = this.filter;
		if (this.everyMonth || f.month || f.from || f.to || f.q || this.filterCount) return;
		const at = this.openId ? this.rows.find((r: Any) => r.id === this.openId) : null;
		const now = this.today.slice(0, 7);
		const m = String(at?.date ?? '').slice(0, 7) || (this.filterBounds.lastMonth && this.filterBounds.lastMonth < now ? this.filterBounds.lastMonth : now);
		this.filter = M.filterWithPart(f, 'month', m);
	}
	/** A search looks in every month; without the text the month is back. */
	search(q: string) {
		if (q && this.oneMonth) {
			this.monthBeforeSearch = this.filter.month;
			this.filter = M.filterWithPart(this.filter, 'month', '');
		}
		this.setFilterPart('q', q);
		if (!q && this.monthBeforeSearch) {
			const m = this.monthBeforeSearch;
			this.monthBeforeSearch = '';
			if (!this.filter.month && !this.filter.from && !this.filter.to) this.filter = M.filterWithPart(this.filter, 'month', m);
		}
	}
	filterBounds: Any = $derived(M.filterBounds(this.transactions));

	billText: Record<string, string> = $derived.by(() => {
		const m: Record<string, string> = {};
		for (const r of this.snap?.receipts ?? []) {
			if (r.state !== 'linked' || !r.transactionId) continue;
			const items = (r.items ?? []).map((x: Any) => x.name || x.description || '').join(' ');
			m[r.transactionId] = [r.merchant || '', r.title || '', items].join(' ');
		}
		return m;
	});
	/** Items: every bill item name with its shop prices and history (snapshot.goods, lib/goods.ts). */
	goods: Any[] = $derived(this.snap?.goods ?? []);
	/** People for splits and the bill splitter's saved groups (txdb splits). */
	/** Data that a device saved before an update has no other names and no parts yet. */
	people: Any[] = $derived((this.snap?.people ?? []).map((p: Any) => (p.also && p.parts ? p : { also: [], parts: [], ...p })));
	/** Persons of the bank payments that are in no split yet. */
	contacts: Any[] = $derived(this.snap?.contacts ?? []);
	groups: Any[] = $derived(this.snap?.groups ?? []);
	receipts: Any[] = $derived(
		[...(this.snap?.receipts ?? [])].sort((a: Any, b: Any) => String(b.date ?? '').localeCompare(String(a.date ?? '')))
	);
	/** transaction id → every photo linked to it: a UPI screen or a petrol photo can be beside the shop's bill. */
	receiptsByTxn: Record<string, Any[]> = $derived.by(() => {
		const m: Record<string, Any[]> = {};
		for (const r of this.snap?.receipts ?? []) {
			if (r.state !== 'linked' || !r.transactionId) continue;
			for (const id of [r.transactionId, ...(r.refundIds ?? [])]) (m[id] ??= []).push(r);
		}
		return m;
	});
	/** transaction id → the bill its items and shares come from. */
	receiptByTxn: Record<string, Any> = $derived.by(() => {
		const m: Record<string, Any> = {};
		for (const [id, list] of Object.entries(this.receiptsByTxn)) {
			const r = mainBill(list);
			if (r) m[id] = r;
		}
		return m;
	});
	/** Pairs of bills that look like one order, and the orders on their way. */
	sameOrder: { id: string; page_id: string; same_id: boolean; checking?: boolean; what?: 'more' | 'same' | 'info' | 'picture'; items?: number; same?: string[] }[] = $derived(this.snap?.sameOrder ?? []);
	deliveries: Delivery[] = $derived(this.snap?.deliveries ?? []);
	/** Payments whose category the local model picked, or wants to change. */
	aiWaiting: Any[] = $derived(this.transactions.filter((t: Any) => t.ai));
	/** The model's run, while it works. */
	aiRun: { running: boolean; done: number; total: number; /** What it writes now, and which model writes. */ says?: string; model?: string } | null = $state(null);
	/** Payments asked about by hand, until the answer is here. */
	aiAsking: Record<string, boolean> = $state({});
	toLink: number = $derived((this.snap?.receipts ?? []).filter(needsLink).length);
	scanning = $state(false);
	linkedIds: Record<string, boolean> = $derived.by(() => {
		const m: Record<string, boolean> = {};
		for (const r of this.snap?.receipts ?? []) {
			if (r.state !== 'linked' || !r.transactionId) continue;
			m[r.transactionId] = true;
			for (const id of r.refundIds ?? []) m[id] = true;
		}
		return m;
	});

	/** The rows after every filter part except the category: what the
	 *  category counts are taken from. */
	beforeCategory: Any[] = $derived(this.rowsWith({}));
	/** The rows that the filter would show with some parts changed: for the counts beside a choice. */
	rowsWith(change: Any): Any[] {
		const f = { ...this.filter, ...change };
		const rows = M.filterTransactions(this.transactions, f, {
			nameOverrides: this.merchantNames,
			linkedIds: this.linkedIds,
			today: this.today,
			notes: this.txnNotes,
			bills: this.billText
		});
		return moreFilter(rows, f, { receipts: this.receiptsByTxn, notes: this.txnNotes });
	}
	/** The same, with the picked categories: how long the list would be. */
	listWith = (change: Any): Any[] => filterByPicks(this.rowsWith(change), this.picks);
	filtered: Any[] = $derived(filterByPicks(this.beforeCategory, this.picks));
	/** The list without the petrol returns: each is in its petrol payment. A search or a filter shows them. */
	private joined: Any[] = $derived(this.filterCount || this.filter.q ? this.filtered : this.filtered.filter((t: Any) => !t.fuelReturn));
	rows: Any[] = $derived(
		M.flattenGroups(
			M.groupByDate(M.collapseTransfers(this.joined, this.snap?.transfers ?? [], this.transactions), this.today)
		)
	);
	/** Rows not reviewed yet (the header badge, N TO REVIEW). */
	toReview: number = $derived(this.transactions.filter((t: Any) => !t.tracked && !t.accountClosed && !t.fuelReturn).length);

	// ---- loading ---------------------------------------------------------

	init() {
		void looks.check();
		void splits.read();
		this.stopped = false; // the login page stops the store before the first login
		// Data saved on this device first (device.ts), then the server.
		Promise.all([device.getSaved(SNAP_KEY), device.getSaved('savedAt'), this.restoreSmall()]).then(([cached, at]) => {
			if (cached && !this.snap) {
				try {
					// The etag, then the snapshot.
					const a = cached.indexOf('\n');
					this.snap = JSON.parse(cached.slice(a + 1));
					this.etag = cached.slice(0, a);
					this.cachedAt = at ?? '';
					this.loading = false;
					this.restoreFilter();
				} catch {
					/* an older or broken copy: the server sends a new one */
				}
			}
			this.refresh().then(() => this.restoreFilter());
		});
		const mq = window.matchMedia('(min-width: 900px)');
		this.wide = mq.matches;
		mq.addEventListener('change', (e) => (this.wide = e.matches));
		this.connect();
		this.loadAbout();
		this.loadBanks();
		// "Today" moves at midnight even with the page left open.
		setInterval(() => {
			this.now = Date.now();
			const t = M.todayIso();
			if (t !== this.today) this.today = t;
		}, 60_000);
		// back online, or the page came back from the back/forward cache (a PWA resumed): the stream may be
		// stale and changes may have been missed
		window.addEventListener('online', () => {
			this.connect();
			this.refresh();
		});
		window.addEventListener('pageshow', (e) => {
			if (e.persisted) {
				this.connect();
				this.refresh();
			}
		});
		document.addEventListener('visibilitychange', () => {
			if (document.visibilityState === 'visible') {
				this.today = M.todayIso();
				this.now = Date.now();
				this.refresh();
			}
		});
	}

	// One refresh at a time: a second ask while one runs is kept and run after it, so an older answer can
	// never land after a newer one and keep old data on screen.
	private inFlight: Promise<void> | null = null;
	private again = false;
	private againForce = false;
	private staleTimer: ReturnType<typeof setTimeout> | undefined;
	async refresh(force = false) {
		// A write that hangs must not keep old data on the page for minutes.
		if (this.pendingWrites > 0 && Date.now() - this.lastWriteAt < 20_000) {
			this.stale = true;
			// Nobody may ask again: look once more when the wait is over.
			this.staleTimer ??= setTimeout(() => {
				this.staleTimer = undefined;
				if (this.stale) this.refresh();
			}, this.lastWriteAt + 20_000 - Date.now());
			return;
		}
		if (this.stopped) return;
		if (this.inFlight) {
			this.again = true;
			this.againForce ||= force;
			return this.inFlight;
		}
		this.inFlight = this.refreshOnce(force);
		try {
			await this.inFlight;
		} finally {
			this.inFlight = null;
		}
		if (this.again) {
			const f = this.againForce;
			this.again = false;
			this.againForce = false;
			await this.refresh(f);
		}
	}
	private async refreshOnce(force: boolean) {
		this.refreshing = true;
		try {
			// Nothing saved yet: draw from the small recent summary first.
			if (!this.snap) {
				try {
					const sum = await getSnapshot(null, 'summary');
					if (sum && !this.snap) {
						this.snap = JSON.parse(sum.text);
						this.partial = true;
						this.loading = false;
					}
				} catch {
					/* the full read below reports the error */
				}
			}
			// With no live stream nobody told us about changes, so what the bridge holds may be old.
			if (force || this.source?.readyState !== 1) invalidate();
			const wrote = this.writeNo;
			const res = await getSnapshot(force || this.partial ? null : this.etag);
			this.offline = false;
			this.refreshError = '';
			void this.sendOutbox();
			// The user changed something while this answer was on its way: it can be from before the change, and
			// would put the old value back on the screen. Drop it and ask again after the change is saved.
			if (this.snap && !this.partial && this.writeNo !== wrote) {
				if (this.pendingWrites > 0) this.stale = true;
				else this.again = true;
				return;
			}
			if (res) {
				const before = this.snap && !this.partial ? new Set<string>(this.transactions.map((t: Any) => t.id)) : null;
				const next = JSON.parse(res.text);
				// A part that did not load keeps what is on screen (also after a reload).
				if (this.snap && next.owner && this.snap.owner === next.owner && next.failed?.length) for (const part of next.failed) for (const k of PART_KEYS[part] ?? []) next[k] = this.snap[k] ?? next[k];
				this.snap = next;
				// The server read it: its reading takes the place of the first look.
				for (const r of next.receipts ?? []) if (looks.at[r.id] && !r.scanning && r.readState === 'read') looks.drop(r.id);
				this.partial = false;
				if (before) this.markFresh(before);
				this.etag = res.etag;
				device.setSaved(SNAP_KEY, `${res.etag}\n${next.failed?.length ? JSON.stringify(next) : res.text}`);
				// Tells the next start that there is something to draw at once (no data in it).
				save('pw.saved', device.ready() ? '1' : null);
				this.applyPendingLinks();
			}
			// Also when nothing changed: the saved data is right as of now.
			this.cachedAt = new Date().toISOString();
			device.setSaved('savedAt', this.cachedAt);
			this.keepPhotos();
		} catch (e) {
			if (e instanceof ApiError) {
				if (e.status !== 401) this.refreshError = e.message;
			} else {
				this.offline = true;
			}
		} finally {
			this.loading = false;
			this.refreshing = false;
		}
	}

	/** Rows that arrived with the last refresh (a fetch): they slide in and
	 *  glow for a moment (.arrive). Only a handful: a first sync of hundreds
	 *  of rows is not "new rows arriving". */
	fresh = $state.raw<Set<string>>(new Set());
	private freshTimer: ReturnType<typeof setTimeout> | undefined;
	private markFresh(before: Set<string>) {
		const added = this.transactions.filter((t: Any) => !before.has(t.id)).map((t: Any) => t.id);
		if (added.length === 0 || added.length > 40) return;
		this.fresh = new Set(added);
		clearTimeout(this.freshTimer);
		this.freshTimer = setTimeout(() => (this.fresh = new Set()), 2600);
	}

	/** The last banks and about answers, so Accounts and Settings draw at once. */
	private async restoreSmall() {
		const [banks, about, pending, filter] = await Promise.all(['banks', 'about', PENDING_KEY, FILTER_KEY].map(device.getSaved));
		this.savedFilter = filter;
		try {
			if (pending) this.pendingLinks = { ...JSON.parse(pending), ...this.pendingLinks };
			if (banks && !this.banks.length) this.banks = JSON.parse(banks);
			if (about) {
				const x = JSON.parse(about);
				this.developer = !!x.developer;
				this.modules = x.modules ?? {};
			}
		} catch {
			/* old or broken value */
		}
	}

	private source: BridgeEvents | null = null;
	private retry = 1000;
	private watchdog: ReturnType<typeof setTimeout> | undefined;
	private snapSeen = 0;
	/** Any event (the server pings every 15 s) proves the stream is alive. 40 s of silence: it is dead
	 *  without saying so (phone network change, NAT timeout). Reconnect; the open refreshes. */
	private alive() {
		clearTimeout(this.watchdog);
		this.watchdog = setTimeout(() => {
			if (this.source?.readyState !== BridgeEvents.CLOSED) this.connect();
		}, 40_000);
	}

	/** Called when the server answers again: it may have a new version of the app. */
	onback: (() => void) | undefined;
	/** A new version of the app is ready: a reload shows it. */
	newVersion = $state(false);
	/** The user is gone from this device: nothing of them stays on the page. */
	stop() {
		clearTimeout(this.watchdog);
		this.stopped = true;
		this.source?.close();
		looks.clear();
		splits.clear();
		this.snap = null;
		this.etag = null;
		this.banks = [];
	}
	private stopped = false;

	/** Bill photos of the last 90 days are saved for the time the server is out of reach. The
	 *  service worker saves each one that passes through it. */
	private keeping = false;
	private async keepPhotos() {
		const net = (navigator as Any).connection;
		if (this.keeping || !device.ready() || !navigator.serviceWorker?.controller || net?.saveData) return;
		this.keeping = true;
		try {
			const from = new Date(Date.now() - 90 * 86_400_000).toISOString().slice(0, 10);
			const saved = await device.photos();
			// Full: a new photo would push out one that this loop then asks for again, for ever.
			if (saved.reduce((n, p) => n + p.size, 0) > device.PHOTO_LIMIT * 0.9) return;
			const have = new Set(saved.map((p) => p.path));
			for (const r of [...(this.snap?.receipts ?? [])]) {
				if (!r.storedPath || !(r.date >= from)) continue;
				for (const id of [r.id, ...(r.pages ?? []).map((p: Any) => p.id)]) {
					const path = this.photoUrl(id);
					if (have.has(path)) continue;
					if (this.offline || !device.ready()) return;
					await fetch(path).then((x) => x.blob()).catch(() => null);
					await new Promise((ok) => setTimeout(ok, 300));
				}
			}
		} finally {
			this.keeping = false;
		}
	}

	connect() {
		if (this.stopped) return;
		this.source?.close();
		const es = new BridgeEvents();
		this.source = es;
		es.onopen = () => {
			this.retry = 1000;
			this.offline = false;
			this.alive();
			// changes made while the stream was down sent no event, and after a start with no server there is
			// nothing yet: ask now (it costs nothing when nothing changed)
			this.refresh();
			this.onback?.();
		};
		es.onerror = () => {
			clearTimeout(this.watchdog);
			es.close();
			// A dropped event stream alone (screen off, a proxy timeout) is
			// not "offline": ask the server once before saying so (QA R1-12).
			api.get('/session')
				.then((s) => {
					// It answers again, but this device has no session there (an offline login).
					// Or the session there is another user's.
					if (!(s as Any).loggedIn || (device.who() && (s as Any).username !== device.who())) onUnauthorized?.();
					if (this.source === es) this.offline = false;
				})
				.catch((e) => {
					if (this.source === es) this.offline = !(e instanceof ApiError && e.status > 0);
				});
			setTimeout(() => this.connect(), this.retry);
			this.retry = Math.min(this.retry * 2, 10_000);
		};
		const on = (name: string, fn: (d: Any) => void) =>
			es.addEventListener(name, (ev) => {
				this.alive();
				try {
					fn(JSON.parse((ev as MessageEvent).data));
				} catch {
					/* malformed event */
				}
			});
		on('snapshot', () => {
			this.snapSeen++;
			this.refresh();
		});
		// the server dropped events for this page (it fell behind): reload everything
		on('resync', () => this.refresh(true));
		on('ping', () => {});
		on('snapshot-error', (d) => (this.refreshError = d.error || 'the data refresh failed'));
		on('ai', (d) => this.aiProgress(d));
		on('day-changed', () => (this.today = M.todayIso()));
		on('fetches', (d) => this.takeFetches(d));
		on('fetch-done', () => void this.loadBanks());
		on('job', (d) => {
			// A scan streams the model's reply token by token: keep far more of it.
			const lines = [...(this.jobLines[d.job] ?? []), d.line].slice(d.job === 'scan' ? -6000 : -200);
			this.jobLines = { ...this.jobLines, [d.job]: lines };
		});
		on('job-done', (d) => {
			if (d.job === 'cashew') {
				this.cashewSyncing = null;
				this.toast(d.ok ? 'Sent to Cashew.' : `Cashew sync failed: ${d.error}`, d.ok ? 'credit' : 'debit');
				return;
			}
			if (d.job === 'scan') {
				this.scanning = false;
				this.toast(d.ok ? 'Receipts read and linked where possible.' : `Reading receipts failed: ${d.error}`, d.ok ? 'credit' : 'debit');
				return;
			}
			this.toast(d.ok ? 'Install finished.' : `Install failed: ${d.error}`, d.ok ? 'credit' : 'debit');
			this.loadBanks();
		});
	}

	async loadAbout() {
		try {
			const a = await api.get<Any>('/about');
			this.developer = !!a.developer;
			this.modules = a.modules ?? {};
			device.setSaved('about', JSON.stringify({ developer: a.developer, modules: a.modules }));
		} catch {
			/* offline */
		}
	}

	async loadBanks() {
		try {
			const b = await api.get<Any>('/banks');
			this.banks = b.banks;
			device.setSaved('banks', JSON.stringify(b.banks));
			const st: Record<string, Any> = {};
			for (const x of b.banks) st[x.id] = x.status;
			this.fetchStatus = st;
		} catch {
			/* offline */
		}
	}

	// ---- fetching --------------------------------------------------------

	/** Reads one bank, or several together. `full`: everything the banks keep, not only the new days. */
	async startFetch(bank: string | string[], full = false) {
		const ids = Array.isArray(bank) ? bank : [bank];
		try {
			const r = await api.post<Any>('/fetch', { ids, full });
			buzz('tap');
			this.dockShut = '';
			for (const n of r.not_started ?? []) if (n.code !== 'busy') this.toast(`${this.bankLabel(n.id)}: ${n.message}`, 'debit');
		} catch (e) {
			this.toast((e as Error).message, 'debit');
		}
	}
	bankLabel = (id: string): string => this.banks.find((b) => b.id === id)?.label ?? 'Bank';

	/** The fetch button: starts, or shows what runs. */
	fetchOrShow() {
		if (!this.anyFetching) return void this.fetchAll();
		this.dockShut = '';
		this.dockOpen = true;
	}

	/** Every bank that is set up, together, the logins too. */
	fetchAll(full = false) {
		const ids = this.banks.filter((b) => b.configured && b.installed).map((b) => b.id);
		if (ids.length === 0) {
			this.toast('No bank is set up yet. Open Settings → Banks.');
			return;
		}
		return this.startFetch(ids, full);
	}

	/** How the last fetch ended, for a moment (the fetch button's tick or cross). */
	fetchOutcome = $state<{ ok: boolean } | null>(null);
	private outcomeTimer: ReturnType<typeof setTimeout> | undefined;
	private showOutcome(ok: boolean) {
		this.fetchOutcome = { ok };
		clearTimeout(this.outcomeTimer);
		this.outcomeTimer = setTimeout(() => (this.fetchOutcome = null), 1600);
	}

	private takeFetches(d: { rows: Fetching[]; lost: number }) {
		const before = this.fetchingNow.length;
		this.fetches = d.rows;
		this.fetchStatus = { ...this.fetchStatus, ...Object.fromEntries(d.rows.map((f) => [f.bank, f])) };
		if (d.lost) this.toast('The fetch stopped: the server was started again.', 'debit');
		// The whole round ended: the button says how, and the dock keeps the words.
		if (before && !this.fetchingNow.length && d.rows.some((f) => f.stage !== 'cancelled')) {
			const ok = !d.rows.some((f) => f.stage === 'error');
			this.showOutcome(ok);
			buzzResult(ok ? 'success' : 'warn');
		}
	}

	/** Sends the answer to the bank's question. Gives back what went wrong, for the dialog
	 *  to show: a toast would lie under it. The answer itself is kept nowhere. */
	async answerBank(value: string, f: { job: string; asks: number }): Promise<string> {
		try {
			await api.post('/fetch/answer', { job: f.job, asks: f.asks, value });
			return '';
		} catch (e) {
			return (e as Error).message;
		}
	}

	/** Stops one bank's fetch, or all of them. */
	async cancelFetch(bank = '') {
		const job = bank ? this.fetchingNow.find((f) => f.bank === bank)?.job : '';
		if (bank && !job) return;
		try {
			await api.post('/fetch/cancel', { job });
		} catch (e) {
			this.toast((e as Error).message, 'debit');
		}
	}

	// ---- writes ----------------------------------------------------------

	/** Applies `patch` to the snapshot at once, then runs the command. A
	 *  failed write reloads the real snapshot, which undoes the patch. */
	async write(args: string[], patch?: (s: Any) => Any): Promise<{ cmd?: string; payments?: number; cmds?: string[] } | null> {
		if (this.offline) {
			// With Retry: a text typed in a field that has closed is not lost.
			this.toast('Needs the server. Try again when it is back.', 'debit', () => this.write(args, patch), 'offline:' + args.slice(0, 2).join(' '));
			return null;
		}
		// A newer change of the same thing: an old failed one must not be sent again over it.
		const target = /^(txn|set|merchant|receipt|person)-(?!.*-many)/.test(args[0]) ? args.slice(0, 2).join(' ') : '';
		if (target) this.toasts = this.toasts.filter((x) => x.key !== 'failed:' + target && x.key !== 'offline:' + target);
		if (patch && this.snap) this.snap = patch(this.snap);
		this.pendingWrites++;
		this.lastWriteAt = Date.now();
		const writeNo = ++this.writeNo;
		let failed = false;
		const seen = this.snapSeen;
		try {
			const done = await api.post<Any>('/txdb', { args, write_no: writeNo });
			// the snapshot event normally follows; if it does not come (a lost event), fetch anyway
			setTimeout(() => {
				if (this.snapSeen === seen && this.pendingWrites === 0) this.refresh();
			}, 4000);
			return done ?? {};
		} catch (e) {
			failed = true;
			this.toast(`Could not save: ${(e as Error).message}`, 'debit', () => this.write(args, patch), target ? 'failed:' + target : undefined);
			return null;
		} finally {
			this.pendingWrites--;
			if (this.pendingWrites === 0 && (this.stale || failed)) {
				this.stale = false;
				this.refresh(true);
			}
		}
	}

	/** With Cashew on, `tracked` means "this row is in Cashew". The sync and the widget's check find that
	 *  by themselves, so it is never set by hand here. */
	get cashewTracks(): boolean {
		return this.developer && !!this.modules?.cashew;
	}
	/** The Cashew sync running on the server's PC (the widget's sync): '' = all rows, an id = that payment
	 *  only, null = none running. */
	cashewSyncing = $state<string | null>(null);
	async cashewSync(only = '') {
		if (this.cashewSyncing !== null) return;
		this.cashewSyncing = only;
		try {
			await api.post('/cashew/sync', only ? { only } : {});
			this.toast(only ? 'Sending this payment to Cashew…' : 'Syncing with Cashew…', '', undefined, 'cashew');
		} catch (e) {
			this.cashewSyncing = null;
			this.toast(`Could not start the Cashew sync: ${(e as Error).message}`, 'debit');
		}
	}

	setReviewed(ids: string[], value: boolean) {
		if (ids.length === 0 || this.cashewTracks) return Promise.resolve(null);
		const set = new Set(ids);
		const args = ids.length === 1 ? ['set-tracked', ids[0], value ? '1' : '0'] : ['set-tracked-many', value ? '1' : '0', ...ids];
		return this.write(args, (s) => ({
			...s,
			transactions: s.transactions.map((t: Any) => (set.has(t.id) ? { ...t, tracked: value } : t))
		}));
	}

	/** Undo for a change of more than one command: the last one goes back first. */
	private back(...cmds: (string | undefined)[]): (() => void) | undefined {
		const ids = cmds.filter((c): c is string => !!c).reverse();
		if (!ids.length) return undefined;
		return async () => {
			for (const id of ids) if (!(await this.write(['undo', id]))) return;
		};
	}
	/** One change of a payment, with Undo. False: it was not saved. */
	private async change(args: string[], patch: (s: Any) => Any, say: string | ((n?: number) => string)): Promise<boolean> {
		const done = await this.write(args, patch);
		if (!done) return false;
		this.toast(typeof say === 'string' ? say : say(done.payments), '', undefined, 'edit', this.back(done.cmd));
		return true;
	}
	/** How many payments carry the name of this one's payee. */
	countOf(groupKey: string): number {
		return groupKey.startsWith('payee:') ? this.transactions.filter((t: Any) => t.groupKey === groupKey).length : 1;
	}
	/** Reviewed or not, with Undo (R, the panel). */
	async toggleReviewed(t: Any) {
		const was = !!t.tracked;
		const done = await this.setReviewed([t.id], !was);
		if (done) this.toast(was ? 'Marked as not reviewed.' : 'Marked as reviewed.', '', undefined, 'edit', this.back(done.cmd));
	}

	/** Every payment from this payee gets the name. '' goes back to the bank's own text. */
	rename(t: { id: string; groupKey: string; name?: string }, name: string) {
		const n = name.trim();
		const many = this.countOf(t.groupKey);
		return this.change(
			n ? ['rename', t.id, n] : ['rename', t.id],
			(s) => ({
				...s,
				transactions: s.transactions.map((x: Any) => (n && x.groupKey === t.groupKey ? { ...x, counterparty: n, groupKey: x.groupKey.startsWith('payee:') ? `payee:${n}` : x.groupKey } : x))
			}),
			!n ? 'The name is the one of the bank again.' : many > 1 ? `${many} payments are now called ${n}.` : `Now called ${n}.`
		);
	}

	/** The note of a payment: the user's own, else the remark typed when it was paid. Only shown, never saved by itself. */
	noteOf(t: Any): string {
		return this.txnNotes[t.id] || M.transactionNote(t) || '';
	}

	// ---- recurring payments ----------------------------------------------
	/** Adds one (`id` empty) or changes one. `txn`: the payment whose payee it follows. */
	saveRecurring(f: Any, id = '', txn = '') {
		return this.change(['recurring-save', JSON.stringify({ id, txn, f })], (s) => s, id ? 'Saved.' : `${f.name} is now a recurring payment.`);
	}
	/** It stopped (a day), or it goes on again (''). */
	endRecurring(r: Any, on: string) {
		return this.change(['recurring-end', r.id, on], (s) => ({ ...s, recurring: s.recurring.map((x: Any) => (x.id === r.id ? { ...x, active: !on, state: on ? 'ended' : x.state } : x)) }), on ? `${r.name} has ended.` : `${r.name} goes on.`);
	}
	removeRecurring(r: Any) {
		return this.change(['recurring-remove', r.id], (s) => ({ ...s, recurring: s.recurring.filter((x: Any) => x.id !== r.id) }), `${r.name} is out of the list. The payments stay.`);
	}
	/** The answer to "Which payment is it?": one of them (or none, ''). */
	pickRecurring(r: Any, yes: string, asked: string[]) {
		const due = r.asks?.find((a: Any) => a.ids.includes(yes) || a.ids.every((i: string) => asked.includes(i)))?.due;
		return this.change(
			['recurring-pick', r.id, yes, ...asked],
			(s) => ({ ...s, recurring: s.recurring.map((x: Any) => (x.id === r.id ? { ...x, asks: (x.asks ?? []).filter((a: Any) => a.due !== due) } : x)) }),
			yes ? 'Counted as its payment.' : 'None of them counts.'
		);
	}
	dismissRecurring(g: Any) {
		return this.change(['recurring-dismiss', g.payeeId], (s) => ({ ...s, recurringFound: s.recurringFound.filter((x: Any) => x.payeeId !== g.payeeId) }), `${g.name} is not asked about again.`);
	}

	vehicles: Vehicle[] = $derived(this.snap?.vehicles ?? []);
	/** Which vehicle these payments were for; null: none again. */
	tagVehicle(ids: string[], id: string | null) {
		const v = this.vehicles.find((x) => x.id === id);
		return this.change(
			['vehicle-tag', id ?? '', ...ids],
			(s) => ({
				...s,
				transactions: s.transactions.map((t: Any) => (ids.includes(t.id) ? { ...t, vehicleId: id ?? undefined } : t)),
				vehicles: (s.vehicles ?? []).map((x: Vehicle) => ({ ...x, txns: [...(x.id === id ? ids : []), ...x.txns.filter((t) => !ids.includes(t))] }))
			}),
			v ? `For ${v.name}.` : 'For no vehicle.'
		);
	}
	removeVehicle(v: Vehicle) {
		return this.change(['vehicle-remove', v.id], (s) => ({ ...s, vehicles: s.vehicles.filter((x: Vehicle) => x.id !== v.id), transactions: s.transactions.map((t: Any) => (t.vehicleId === v.id ? { ...t, vehicleId: undefined } : t)) }), `${v.name} is out of the list. The payments stay.`);
	}
	/** Add or change a vehicle, then its picture (null: none; undefined: as it was). Gives its id; throws in words. */
	async saveVehicle(f: Any, id: string, picture?: { blob: Blob; about: string; source: string } | null): Promise<string> {
		if (this.offline) throw new Error('Needs the server. Try again when it is back.');
		const done = await p2Command(id ? 'vehicle.update' : 'vehicle.add', id ? { id, ...f } : f);
		const vid = id || String(done.result?.id ?? '');
		let noPicture = false;
		if (picture !== undefined) {
			const q = picture?.about || picture?.source ? '?' + new URLSearchParams({ about: picture.about, source_url: picture.source }) : '';
			// The details are saved: a picture that fails must not make them look lost, nor be added twice.
			await p2(`/vehicles/${vid}/photo${q}`, { method: 'POST', raw: picture?.blob ?? new Blob([]) }).catch(() => (noPicture = true));
		}
		await this.refresh();
		this.toast(noPicture ? `${f.name} is saved, but not its picture. Try the picture again.` : `${f.name} is saved.`, noPicture ? 'debit' : '');
		return vid;
	}
	/** Pictures of a model, each colour first. Only the model goes out. */
	async lookUpVehicle(model: string, kind = ''): Promise<Any[]> {
		return (await p2('/vehicles/lookup', { body: { model, kind }, timeout: 70_000 })).found ?? [];
	}

	setNote(id: string, note: string) {
		const n = note.trim();
		return this.change(
			['txn-note', id, n],
			(s) => {
				const notes = { ...(s.txnNotes ?? {}) };
				if (n) notes[id] = n;
				else delete notes[id];
				return { ...s, txnNotes: notes };
			},
			n ? 'Note saved.' : 'Note removed.'
		);
	}

	private categoryPatch(t: Any, category: string, sub: string, onlyThis: boolean) {
		// Only the payments that follow the payee: an own pick, a bill or a rule of the user stays.
		const follows = (x: Any) => ['', 'none', 'payee', 'rule', 'guess'].includes(x.catSource ?? '');
		return (s: Any) => ({
			...s,
			transactions: s.transactions.map((x: Any) =>
				x.id === t.id || (!onlyThis && t.groupKey?.startsWith('payee:') && x.groupKey === t.groupKey && follows(x))
					? { ...x, category, subcategory: sub, categoryBy: onlyThis ? 'txn' : 'payee', catSource: onlyThis ? 'txn' : 'payee', categoryParts: undefined }
					: x
			)
		});
	}
	setCategory(t: Any, category: string, sub: string, onlyThis: boolean) {
		const what = sub ? `${category} › ${sub}` : category;
		return this.change(['txn-category', t.id, category, sub, ...(onlyThis ? ['--only-this'] : [])], this.categoryPatch(t, category, sub, onlyThis), (n) =>
			!onlyThis && (n ?? 1) > 1 ? `${n} payments from ${M.transactionDisplayName(t, this.merchantNames)} are now ${what}.` : `Now ${what}.`
		);
	}
	// ---- select many -----------------------------------------------------
	/** The ticked payments that show: one that a filter hides, or that is gone, is not changed unseen. */
	selectedIds: string[] = $derived(this.selectionMode ? this.rows.filter((r: Any) => this.selected[r.id]).map((r: Any) => r.id) : []);
	/** The row that was ticked last: Shift ticks from there. */
	private lastTick = '';
	endSelect() {
		this.selectionMode = false;
		this.selected = {};
		this.lastTick = '';
	}
	/** Ticks a row or takes the tick away; the first tick starts the mode. With `range`, all rows between. */
	tick(id: string, range = false) {
		const s = { ...this.selected };
		const ids = this.rows.filter((r: Any) => !r.isTransfer).map((r: Any) => r.id);
		const [a, b] = [ids.indexOf(this.lastTick), ids.indexOf(id)];
		if (range && a >= 0 && b >= 0) for (const x of ids.slice(Math.min(a, b), Math.max(a, b) + 1)) s[x] = true;
		else if (s[id]) delete s[id];
		else s[id] = true;
		if (!this.selectionMode) this.closeRow();
		this.selectionMode = true;
		this.selected = s;
		this.lastTick = id;
	}
	tickAll() {
		this.selectionMode = true;
		this.selected = Object.fromEntries(this.rows.filter((r: Any) => !r.isTransfer).map((r: Any) => [r.id, true]));
	}
	/** One change of all ticked payments, with one Undo. The ticks go when it is saved, the mode stays. */
	private async many(args: string[], patch: (s: Any) => Any, say: string) {
		const was = this.selected;
		if (await this.change(args, patch, say)) {
			if (this.selected === was) this.selected = {};
		}
	}
	categoriseMany(ids: string[], category: string, sub: string) {
		const set = new Set(ids);
		return this.many(
			['txn-category-many', category, sub, ...ids],
			(s) => ({ ...s, transactions: s.transactions.map((t: Any) => (set.has(t.id) ? { ...t, category, subcategory: sub, categoryBy: 'txn', catSource: 'txn' } : t)) }),
			`${ids.length === 1 ? '1 payment is' : `${ids.length} payments are`} now ${sub ? `${category} › ${sub}` : category}.`
		);
	}
	reviewMany(ids: string[], value: boolean) {
		const set = new Set(ids);
		return this.many(
			['set-tracked-many', value ? '1' : '0', ...ids],
			(s) => ({ ...s, transactions: s.transactions.map((t: Any) => (set.has(t.id) ? { ...t, tracked: value } : t)) }),
			`${ids.length === 1 ? '1 payment' : `${ids.length} payments`} marked as ${value ? '' : 'not '}reviewed.`
		);
	}

	/** A category picked in a review run: it answers the payment, and the next one opens at once. */
	async reviewPick(t: Any, category: string, sub: string, onlyThis: boolean) {
		this.reviewSent.add(t.id);
		const first = this.write(['txn-category', t.id, category, sub, ...(onlyThis ? ['--only-this'] : [])], this.categoryPatch(t, category, sub, onlyThis));
		this.reviewDone++;
		this.openNext(t.id);
		const done = await first;
		// The category was not saved: the payment stays to review.
		if (!done) return void this.reviewSent.delete(t.id);
		const seen = this.cashewTracks ? null : await this.setReviewed([t.id], true);
		const back = this.back(done.cmd, seen?.cmd);
		const n = done.payments ?? 1;
		this.toast(`${n > 1 && !onlyThis ? `${n} payments are` : `${M.transactionDisplayName(t, this.merchantNames)} is`} now ${sub ? `${category} › ${sub}` : category}.`, '', undefined, 'edit', back && (() => {
			back();
			this.reviewSent.delete(t.id);
			if (!this.reviewRun) return;
			this.reviewDone = Math.max(0, this.reviewDone - 1);
			this.edit(t.id, 'category');
		}));
	}

	// ---- the local model's categories --------------------------------------

	/** Yes: each answer becomes the user's own pick, and the payment is reviewed. */
	async approveAi(ids: string[]) {
		// An answer with only a new name has nothing to approve.
		ids = ids.filter((i) => this.transactions.find((t: Any) => t.id === i)?.ai?.category);
		if (!ids.length) return;
		const set = new Set(ids);
		const n = ids.length;
		const done = await this.write(['ai-accept', ...ids], (s) => ({
			...s,
			transactions: s.transactions.map((t: Any) => (set.has(t.id) && t.ai ? { ...t, category: t.ai.category, subcategory: t.ai.subcategory, categoryBy: 'txn', aiReason: t.ai.reason, ai: undefined, tracked: true } : t))
		}));
		if (!done) return;
		const cmd = done.cmd;
		this.toast(n === 1 ? 'Category approved.' : `${n} categories approved.`, 'credit', undefined, 'ai', cmd ? () => void this.write(['undo', cmd]) : undefined);
	}
	/** A new category (or a subcategory of `parent`) from the picker, its icon found from its name. */
	async newCategory(name: string, parent: string, income: boolean) {
		const icon = guessIcon(name);
		const done = await this.write(['category-new', name.trim(), parent, icon, income ? 'income' : 'expense']);
		if (!done) return false;
		await this.refresh(true);
		this.toast(`Added ${parent ? `${parent} › ${name.trim()}` : name.trim()}.`, 'credit', undefined, 'category-new', this.back(...(done.cmds ?? [])));
		return this.categories.some((c: Any) => (parent ? c.name === parent && (c.subcategories ?? []).includes(name.trim()) : c.name === name.trim()));
	}
	/** Delete a category (with its subcategories); its payments go to `to`, or have none. Undo brings it all back. */
	async removeCategory(cat: string, sub: string, to: { category: string; subcategory: string } | null) {
		const done = await this.write(['category-remove', cat, sub, to?.category ?? '', to?.subcategory ?? '']);
		if (!done) return false;
		await this.refresh(true);
		this.toast(`Deleted ${sub ? `${cat} › ${sub}` : cat}.`, '', undefined, 'category-remove', this.back(done.cmd));
		return true;
	}
	async renameCategory(cat: string, sub: string, name: string) {
		const done = await this.write(['category-rename', cat, sub, name.trim()]);
		if (!done) return false;
		await this.refresh(true);
		this.toast(`Renamed to ${name.trim()}.`, 'credit', undefined, 'category-rename', this.back(done.cmd));
		return true;
	}
	/** Yes to the model's new category: make it (with its subcategory and icons), and file this payment under it. Undo takes it all back. */
	async newAiCategory(t: Any) {
		const n = t.ai?.suggest;
		if (!n) return;
		const sub = n.subcategory || '';
		const icon = hasIcon(n.icon) ? n.icon : guessIcon(sub || n.category);
		const topIcon = hasIcon(n.category_icon) ? n.category_icon : guessIcon(n.category);
		const done = await this.write(['ai-new-category', t.id, n.category, sub, icon, Number(t.amount) > 0 ? 'income' : 'expense', topIcon]);
		if (!done) return;
		await this.refresh(true);
		this.toast(`Added ${sub ? `${n.category} › ${sub}` : n.category}.`, 'credit', undefined, 'ai-new', this.back(...(done.cmds ?? [done.cmd])));
	}

	/** No: a category the model gave goes; one it wanted to change stays. */
	async rejectAi(id: string) {
		const t = this.transactions.find((x: Any) => x.id === id);
		if (!t?.ai || this.offline) return;
		const change = t.ai.change;
		this.snap = { ...this.snap, transactions: this.snap.transactions.map((x: Any) => (x.id === id ? { ...x, ai: undefined, ...(change ? {} : { category: '', subcategory: '', categoryBy: '', tracked: false }) } : x)) };
		try {
			await api.post('/ai/dismiss', { ids: [id] });
			this.toast(change ? 'Kept the category it has.' : 'Category removed.', '', undefined, 'ai', () => void api.post('/ai/restore', { ids: [id] }).catch((e) => this.toast(`Could not undo: ${(e as Error).message}`, 'debit')));
		} catch (e) {
			this.toast(`Could not save: ${(e as Error).message}`, 'debit');
			this.refresh(true);
		}
	}
	/** Ask the model about some payments, whatever category they have. */
	async askAi(ids: string[]) {
		const now = ids.slice(0, 500);
		this.aiAsking = { ...this.aiAsking, ...Object.fromEntries(now.map((i) => [i, true])) };
		try {
			const r = await api.post<Any>('/ai/ask', { ids: now });
			const n = r?.asked ?? now.length;
			this.toast(n === 1 ? 'The AI looks at this payment. This takes about a minute.' : `The AI looks at ${n} payments. This takes a few minutes.`, '', undefined, 'ai');
		} catch (e) {
			this.aiAsking = Object.fromEntries(Object.entries(this.aiAsking).filter(([i]) => !now.includes(i)));
			this.toast((e as Error).message, 'debit', undefined, 'ai');
		}
	}
	private aiProgress(run: Any) {
		this.aiRun = run.running ? { running: true, done: run.done, total: run.total, says: run.says ?? '', model: run.model ?? '' } : null;
		const back = Object.keys(this.aiAsking).filter((i) => run.answers?.[i] || !run.running);
		if (!back.length) return;
		const got = back.map((i) => run.answers?.[i]);
		this.aiAsking = Object.fromEntries(Object.entries(this.aiAsking).filter(([i]) => !back.includes(i)));
		if (run.error && !got.some(Boolean)) return this.toast(`The AI could not answer: ${run.error}`, 'debit', undefined, 'ai');
		const wait = got.filter((a) => a === 'waiting').length;
		if (back.length === 1) this.toast(wait ? 'The AI has an answer for this payment.' : got[0] === 'same' ? 'The AI agrees with the category it has.' : 'The AI found no better category.', wait ? 'credit' : '', undefined, 'ai');
		else this.toast(wait ? `The AI has ${wait} answers for you to check.` : 'The AI found nothing to change.', wait ? 'credit' : '', undefined, 'ai');
	}
	/** The card at the top was read or put away: it comes back only for newer answers. */
	aiSeen() {
		const at = this.snap?.ai?.newest;
		if (at && this.snap.ai.fresh) this.write(['ai-seen', at], (s) => ({ ...s, ai: { ...s.ai, fresh: 0 } }));
	}
	/** Transactions with only the answers that wait. */
	showAi() {
		this.aiSeen();
		this.closeRow();
		this.category = '';
		this.subcategory = '';
		this.picks = [];
		this.filter = M.filterWithPart(M.defaultFilter(), 'ai', 'only');
	}

	setBillPaid(acct: string, value: boolean) {
		this.write(['bill-paid', acct, value ? '1' : '0'], (s) => ({
			...s,
			bills: { ...(s.bills ?? {}), [acct]: { ...((s.bills ?? {})[acct] ?? {}), markedPaid: value } }
		}));
	}

	/** Take the bank's figure for a card whose payments do not add up to it. */
	acceptBankFigure(accountId: string) {
		this.write(['card-accept-bank', accountId]);
	}

	// ---- review run (TR2) -------------------------------------------------

	/** A pass through the rows to review: each opens in edit mode, and a
	 *  category pick (or "Mark reviewed") moves on to the next one. */
	reviewRun = $state(false);
	private reviewSkipped = new Set<string>();
	reviewLeft: number = $derived(this.reviewRun ? this.toReview : 0);

	startReview() {
		if (this.cashewTracks) return; // nothing to mark by hand: in Cashew is found by the sync
		this.showReview();
		this.reviewSkipped.clear();
		this.reviewSent.clear();
		this.reviewRun = true;
		this.reviewDone = this.reviewSkips = 0;
		this.reviewNext();
	}
	/** Answered in this run, maybe not saved yet: the run does not go back to them. */
	private reviewSent = new Set<string>();
	/** Payments answered in this run. */
	reviewDone = $state(0);
	/** Payments passed over in this run; they stay to review. */
	reviewSkips = $state(0);
	/** Marks `doneId` reviewed (when given) and opens the next row to review. */
	reviewNext(doneId?: string) {
		if (doneId) {
			this.reviewDone++;
			if (this.cashewTracks) this.reviewSkipped.add(doneId);
			else {
				const t = this.transactions.find((x: Any) => x.id === doneId);
				if (t && !t.tracked) void this.toggleReviewed(t);
			}
		}
		this.openNext(doneId);
	}
	private openNext(doneId?: string) {
		const next = this.transactions.find(
			(t: Any) => !t.tracked && !t.accountClosed && t.id !== doneId && !this.reviewSkipped.has(t.id) && !this.reviewSent.has(t.id)
		);
		if (!next) {
			this.stopReview();
			this.toast(this.toReview > (doneId ? 1 : 0) ? 'Review run finished. Skipped rows stay to review.' : 'Review done. Every row is checked.', 'credit');
			return;
		}
		this.edit(next.id, 'category');
		this.jumpId = next.id;
	}
	skipReview() {
		if (this.openId) this.reviewSkipped.add(this.openId);
		this.reviewSkips = this.reviewSkipped.size;
		this.reviewNext();
	}
	stopReview() {
		this.reviewRun = false;
		this.closeRow();
	}

	/** Opens the row and puts the focus in its name, note or category (F2, N, C). */
	edit(id: string, what: Want = 'name') {
		this.openId = id;
		this.want = { id, what };
	}
	/** Opens and closes "From the bank" (I). */
	explain(id: string) {
		this.openId = id;
		this.infoId = this.infoId === id ? null : id;
	}
	closeRow() {
		this.openId = this.infoId = null;
		this.want = null;
	}
	/** Shows a payment in the list, wherever it is: the row opens, the list goes to it. The page goes to
	 *  /transactions itself (lib/open.ts). */
	showTransaction(id: string) {
		let t = this.transactions.find((x: Any) => x.id === id);
		if (t?.fuelReturn) t = this.transactions.find((x: Any) => x.id === (id = t.refundOf)) ?? t;
		const row = t?.transferId ?? (t?.transferSelf ? 'self:' + id : id);
		this.closeRow();
		this.endSelect();
		if (this.reviewRun) this.reviewRun = false;
		if (!this.rows.some((r: Any) => r.id === row)) {
			const [filter, picks] = [this.filter, this.picks];
			const was = this.filterCount > 0 || !!filter.q;
			this.clearFilters();
			// Only its month, when the list goes by month.
			const at = this.rows.find((r: Any) => r.id === row);
			if (at?.date && !this.everyMonth) this.filter = M.filterWithPart(this.filter, 'month', String(at.date).slice(0, 7));
			if (was) this.toast('The filters are cleared to show this payment.', '', undefined, 'filter', () => { this.filter = filter; this.picks = picks; this.saveFilter(); });
		}
		this.openId = row;
		this.jumpId = row;
	}

	// ---- receipts and notes ----------------------------------------------

	private patchReceipt(id: string, patch: Any) {
		return (s: Any) => ({ ...s, receipts: (s.receipts ?? []).map((r: Any) => (r.id === id ? { ...r, ...patch } : r)) });
	}
	// ---- trips (txdb trips; the snapshot reloads after each write)
	trips: Any[] = $derived(this.snap?.trips ?? []);
	async createTrip(name: string, start: string, end: string, place = '', budget: number | null = null) {
		await this.write(['trip-create', name, start, end, ...(place ? ['--place', place] : []), ...(budget != null ? ['--budget', String(budget)] : [])]);
	}
	async editTrip(id: string, name: string, start: string, end: string, place = '', budget: number | null = null) {
		await this.write(['trip-edit', String(id), name, start, end, '--place', place, '--budget', budget != null ? String(budget) : '-']);
	}
	deleteTrip(id: string) {
		return this.write(['trip-delete', String(id)]);
	}
	addToTrip(id: string, txnId: string) {
		return this.write(['trip-add', String(id), txnId]);
	}
	removeFromTrip(id: string, txnId: string) {
		return this.write(['trip-remove', String(id), txnId]);
	}
	/** Categories that never join a trip by themselves (txdb trip-never). */
	/** Parts of the data that did not load (the pages show what they had). */
	failed: string[] = $derived(this.snap?.failed ?? []);
	tripNever: string[] = $derived(this.snap?.tripNever ?? []);
	setTripNever(category: string, on: boolean) {
		return this.write(['trip-never', category, on ? '1' : '0'], (s) => ({
			...s,
			tripNever: on ? [...(s.tripNever ?? []), category] : (s.tripNever ?? []).filter((c: string) => c !== category)
		}));
	}
	/** Rent and subscriptions paid in a trip's dates: part of the trip or not. */
	setTripRecurring(on: boolean) {
		return this.write(['trip-recurring', on ? '1' : '0'], (s) => ({ ...s, tripCountsRecurring: on }));
	}
	setTripBudget(id: string, category: string, amount: number | null) {
		return this.write(['trip-budget', String(id), category, amount != null ? String(amount) : '-']);
	}

	// ---- refunds (txdb refunds; same commands as the widget, Panel.qml linkRefund … unexpectRefund)
	linkRefund(refundId: string, originalId: string, note = '') {
		this.write(['refund-link', refundId, originalId || '-', note]);
	}
	confirmRefund(refundId: string) {
		this.write(['refund-yes', refundId]);
	}
	/** Every petrol return into its petrol payment; one Undo takes all back. */
	matchFuelReturns() {
		return this.change(['fuel-returns'], (s) => ({ ...s, fuelReturns: 0 }), 'Petrol returns are in their payments.');
	}
	unlinkRefund(refundId: string) {
		this.write(['refund-unlink', refundId]);
	}
	markNotRefund(refundId: string) {
		this.write(['refund-not', refundId]);
	}
	async allowRefund(refundId: string) {
		await this.write(['refund-restore', refundId]);
		this.write(['refund-verify']);
	}
	setRefundMode(refundId: string, mode: 'income' | 'skip' | 'lent') {
		this.write(['refund-mode', refundId, mode]);
	}
	expectRefund(originalId: string) {
		this.write(['refund-expect', originalId]);
	}
	unexpectRefund(originalId: string) {
		this.write(['refund-unexpect', originalId]);
	}

	// ---- splits (same commands as the widget; the snapshot reloads after each)
	/** Saves the split; false: it was not saved. */
	async splitTxn(id: string, people: { person: string; amount: number }[], detail: Any): Promise<boolean> {
		const done = await this.write(['txn-split', id, ...people.map((p) => `${p.person}=${p.amount}`), ...(detail ? ['--detail', JSON.stringify(detail)] : [])]);
		if (!done) return false;
		const sum = people.reduce((a, p) => a + p.amount, 0);
		this.toast(`Split saved. ${people.length === 1 ? `${people[0].person} owes` : `${people.length} people owe`} ${money(sum)}.`, '', undefined, 'edit', this.back(done.cmd));
		return true;
	}
	/** My part of a split payment by bill item: only the categories change. `mine`: rupees, line from 1. */
	async splitCategories(id: string, bill: string, items: { line: number; category: string; subcategory: string; people: string[]; me: boolean; mine: number }[]): Promise<boolean> {
		const done = await this.write(['split-categories', id, bill, JSON.stringify(items)]);
		if (!done) return false;
		this.toast('Categories saved.', '', undefined, 'edit', this.back(done.cmd));
		return true;
	}
	async unsplitTxn(id: string): Promise<boolean> {
		const done = await this.write(['txn-unsplit', id]);
		if (!done) return false;
		this.toast('The split is removed.', '', undefined, 'edit', this.back(done.cmd));
		return true;
	}
	/** One change of a person or their parts, with Undo. */
	private async personWrite(say: string, args: string[]): Promise<boolean> {
		const done = await this.write(args);
		if (done) this.toast(say, '', undefined, 'edit', this.back(done.cmd));
		return !!done;
	}
	/** These parts came back: with the credit that paid them, or as cash. */
	settleParts(who: string, ids: string[], credit = '', sum = 0) {
		return this.personWrite(`${who} paid back ${money(sum)}.`, ['parts-settle', credit, ...ids]);
	}
	unsettlePart(who: string, id: string) {
		return this.personWrite(`${who} owes this part again.`, ['part-unsettle', id]);
	}
	renamePerson(id: string, name: string) {
		return this.personWrite(`The name is now ${name}.`, ['person-rename', id, name]);
	}
	/** Two names of one person: `from` is a person or only a name in my payments. */
	joinPerson(from: { id?: string; name: string }, into: { id: string; name: string }) {
		return this.personWrite(`${from.name} is now part of ${into.name}.`, from.id ? ['person-merge', from.id, into.id] : ['person-name-add', into.id, from.name]);
	}
	dropName(id: string, name: string) {
		return this.personWrite(`${name} is a separate name again.`, ['person-name-remove', id, name]);
	}
	settleSplit(id: string, person: string, creditId = '') {
		this.write(creditId ? ['split-settle', id, person, creditId] : ['split-settle', id, person]);
	}
	/** A person paid their part back (or not after all): with the credit it came in as, when there is one,
	 *  about that amount and within 60 days of the payment. Else it counts as cash. */
	markPaid(t: Any, who: string, settled: boolean) {
		if (!settled) return this.unsettleSplit(t.id, who);
		const share = (t.split?.people ?? []).find((p: Any) => p.person === who)?.share ?? 0;
		const end = new Date(t.date);
		end.setDate(end.getDate() + 60);
		const until = end.toISOString().slice(0, 10);
		const credit = this.transactions.find((x: Any) => x.amount > 0 && x.date >= t.date && x.date <= until && Math.abs(x.amount - share) < 1);
		this.settleSplit(t.id, who, credit?.id ?? '');
	}
	unsettleSplit(id: string, person: string) {
		this.write(['split-unsettle', id, person]);
	}
	addPerson(name: string): string {
		name = name.trim();
		if (!name) return '';
		const have = this.people.find((p: Any) => p.name.toLowerCase() === name.toLowerCase());
		if (have) return have.name;
		this.write(['person-add', name], (s) => ({ ...s, people: [...(s.people ?? []), { name, source: 'manual', count: 0, lastDate: '' }] }));
		return name;
	}
	/** The name as the people list has it; '' for nobody or for me. Saves nothing. */
	personName(name: string): string {
		name = name.trim().replace(/\s+/g, ' ');
		if (/^(you|me)$/i.test(name)) return '';
		return this.personOf(name)?.name ?? name;
	}
	/** The person (or the name in my payments) with this name, or with it as another name. */
	personOf(name: string): Any {
		const low = name.trim().replace(/\s+/g, ' ').toLowerCase();
		return [...this.people, ...this.contacts].find((p: Any) => [p.name, ...(p.also ?? [])].some((n: string) => n.toLowerCase() === low));
	}
	saveGroup(name: string, members: string[]) {
		name = name.trim();
		if (!name || !members.length) return;
		this.write(['group-save', name, ...members], (s) => ({
			...s,
			groups: [...(s.groups ?? []).filter((g: Any) => g.name.toLowerCase() !== name.toLowerCase()), { name, members: [...members] }]
		}));
	}
	deleteGroup(name: string) {
		this.write(['group-delete', name], (s) => ({ ...s, groups: (s.groups ?? []).filter((g: Any) => g.name !== name) }));
	}

	/** A write on a bill that says what it did, with Undo. */
	private async billWrite(text: string, args: string[], patch?: (s: Any) => Any) {
		const done = await this.write(args, patch);
		if (!done) return;
		const cmd = done.cmd;
		this.toast(text, '', undefined, 'bill', cmd ? () => void this.write(['undo', cmd]) : undefined);
	}
	linkReceipt(id: string, txnId: string) {
		return this.billWrite('Linked to the payment.', ['receipt-link', id, txnId], this.patchReceipt(id, { state: 'linked', transactionId: txnId, suggestedTxn: null }));
	}
	/** One hand edit of a bill, saved at once with Undo (receipts/bill-patch.ts). False: nothing to save. */
	editBill(id: string, ops: BillOp[], text = 'Saved.'): boolean {
		const r = this.receipts.find((x: Any) => x.id === id);
		if (!r) return false;
		if (ops.some((o) => o.op === 'item-remove') && r.transactionId && this.transactions.find((t: Any) => t.id === r.transactionId)?.split) {
			this.toast('This bill is split. Remove the split first, then the item.', 'debit', undefined, 'bill');
			return false;
		}
		const patch = billPatch(r.details, { merchant: r.merchant, date: r.date, total: r.total }, ops, (k) => !!r.items?.[k]?.photo, !r.transactionId);
		if (!patch) return false;
		if (patch.total !== undefined && ops.every((o) => o.op.startsWith('item'))) text += ` The total is now ₹${M.formatGrouped(patch.total)}.`;
		void this.billWrite(text, ['receipt-patch', id, JSON.stringify(patch)], this.patchReceipt(id, patchedReceipt(r, patch)));
		return true;
	}
	/** Which of a bill's two days counts: the printed one or the photo's. */
	pickDay(id: string, from: 'printed' | 'photo') {
		const r = this.receipts.find((x: Any) => x.id === id);
		const day = r?.days?.[from];
		if (!day) return;
		const patch = { date: day, details: { date_from: from } };
		void this.billWrite('Date saved.', ['receipt-patch', id, JSON.stringify(patch)], this.patchReceipt(id, { date: day, days: { ...r.days, from } }));
	}
	/** Yes, the payment Pennywise found for this bill is the one. */
	confirmReceipt(id: string, txnId: string) {
		this.write(['receipt-confirm', id], this.patchReceipt(id, { state: 'linked', transactionId: txnId, suggestedTxn: null, needsReview: false }));
	}
	/** Category and people per bill item (bill.assign). picks: one per line, 1-based. */
	assignReceipt(id: string, picks: { line: number; category: string; subcategory: string; people: string[]; me: boolean; mode?: string; values?: Record<string, number> }[], whole: Any = null, extras?: 'equal' | 'percent') {
		// Not said: what the bill has.
		const how = extras ?? this.receipts.find((r: Any) => r.id === id)?.assignExtras ?? 'percent';
		const assign = Object.fromEntries(picks.map((p) => [p.line, { category: p.category, subcategory: p.subcategory, people: p.people, me: p.me, ...(p.mode ? { mode: p.mode, values: p.values } : {}) }]));
		return this.write(['receipt-assign', id, JSON.stringify(picks), JSON.stringify(whole ?? null), how], this.patchReceipt(id, { assign, assignWhole: whole, assignExtras: how, assignFresh: true }));
	}
	/** The payment's category, trip and note, set on the bill (all of it, each time). */
	planReceipt(id: string, plan: { category: string; subcategory: string; tripId: string | null; note: string }) {
		return this.write(['receipt-plan', id, JSON.stringify(plan)], this.patchReceipt(id, { plan }));
	}
	unlinkReceipt(id: string) {
		return this.billWrite('Moved back to the bills to link.', ['receipt-unlink', id], this.patchReceipt(id, { state: 'unmatched', transactionId: null, suggestedTxn: null }));
	}
	receiptCash(id: string) {
		return this.billWrite('Marked as paid in cash.', ['receipt-cash', id], this.patchReceipt(id, { state: 'cash', transactionId: null }));
	}
	receiptIgnore(id: string) {
		return this.billWrite('Marked as not a bill.', ['receipt-ignore', id], this.patchReceipt(id, { state: 'ignored', transactionId: null }));
	}
	/** Yes, the kind the reader was not sure of is right. Nothing is read again. */
	keepBillKind(id: string, kind: KindId) {
		return this.billWrite('Saved.', ['bill-kind', id, kind], this.patchReceipt(id, { kindSure: true }));
	}
	/** The user says what the photo is; it is read again as that. */
	async setBillKind(id: string, kind: KindId) {
		if (!(await this.write(['bill-kind', id, kind], this.patchReceipt(id, { kind, kindSure: true })))) return;
		await this.rereadReceipt(id, `Reading the photo again as: ${kindOf({ kind }).label.toLowerCase()}.`);
	}
	/** `pageId` becomes one more photo of the bill `id`. */
	joinBills(id: string, pageId: string) {
		const p = this.sameOrder.find((x) => x.id === id && x.page_id === pageId);
		return this.billWrite('Joined into one bill.', ['bill-join', id, pageId, JSON.stringify(p?.same ?? [])], this.withoutPair(id, pageId));
	}
	notSameOrder(a: string, b: string) {
		return this.billWrite('Kept as two bills.', ['bill-not-same', a, b], this.withoutPair(a, b));
	}
	private withoutPair(a: string, b: string) {
		return (s: Any) => ({ ...s, sameOrder: (s.sameOrder ?? []).filter((p: Any) => !(p.id === a && p.page_id === b)) });
	}
	separatePage(pageId: string) {
		return this.billWrite('The photo is its own bill again.', ['bill-separate', pageId]);
	}
	/** One more screenshot of a bill, straight from a file. */
	async addPage(id: string, file: File) {
		try {
			await uploadBill(file.type || isPdf(file) ? file : new File([file], file.name, { type: 'image/jpeg' }), undefined, id, this.pdfPassword(file.name));
			this.toast('Screenshot added to this bill. Reading it now.', 'credit', undefined, 'bill');
		} catch (e) {
			if ((e as { status?: number }).status === 0) this.offline = true;
			this.toast(`Could not add it: ${(e as Error).message}`, 'debit', undefined, 'bill');
		}
	}
	/** "Received it?": the answer for a payment, or for a bill that has none yet. */
	setDelivery(to: Target, answer: Answer, dueOn = '') {
		const at = to.txnId ? ['txn', to.txnId] : ['bill', to.billId ?? ''];
		return this.billWrite(answerText[answer], ['delivery-set', ...at, answer, ...(dueOn ? [dueOn] : [])], (s) => ({ ...s, deliveries: answered(s.deliveries ?? [], to, answer, dueOn) }));
	}
	/** Two photos of one bill: only `id` stays, with everything that was set on the other. */
	keepOneBill(id: string, drop: string) {
		return this.billWrite('Only this photo is kept. The other one is gone.', ['receipt-keep-one', id, drop], (s: Any) => ({ ...s, sameOrder: (s.sameOrder ?? []).filter((p: Any) => ![p.id, p.page_id].includes(drop)), receipts: (s.receipts ?? []).filter((r: Any) => r.id !== drop) }));
	}
	removeReceipt(id: string) {
		return this.billWrite('Bill removed.', ['receipt-remove', id], (s: Any) => ({ ...s, receipts: (s.receipts ?? []).filter((r: Any) => r.id !== id) }));
	}
	/** A bill typed as lines ("Milk 60", one item per line), filed on the transaction. */
	noteBill(txnId: string, text: string) {
		this.write(['note-bill', txnId, text.replace(/\n/g, '\\n')]);
	}
	/** Applies an edited bill: the commands from receiptCommands(), in order. */
	async saveReceiptItems(rid: string, cmds: string[][], newItems: Any[], header: Any) {
		if (cmds.length === 0) return;
		// Pennywise 2 saves the whole bill in one change (one undo).
		await this.write(['receipt-save', rid, JSON.stringify({ items: newItems, header })], this.patchReceipt(rid, { items: newItems, ...header }));
	}
	/** Where a receipt's photo is shown from. */
	photoUrl(id: string): string {
		return billPhoto(id, this.snap?.photoTurns?.[id]);
	}
	/** The user turned a photo by `by` degrees from how it shows now: every device shows it so from now on. */
	async turnPhoto(id: string, by: number) {
		try {
			await turnBillPhoto(id, ((this.snap?.photoTurns?.[id] ?? 0) + by) % 360);
		} catch (e) {
			this.toast((e as Error).message, 'debit');
		}
	}
	/** For lists and small tiles: the photo itself can have many MB. */
	smallPhotoUrl(id: string): string {
		return smallPhoto(id, this.snap?.photoTurns?.[id]);
	}
	/** Where one item's photo is shown from (`line` counts from 1, as the items do). */
	/** The film's poster, cut out of a ticket's photo: the picture number that no item has. */
	posterUrl(r: any): string {
		return r?.kind === 'movie' && r.poster ? this.itemPhotoUrl(r.poster, 1_000_000) + (r.posterV ? `?v=${r.posterV}` : '') : '';
	}
	/** Films this visit asked for already: a ticket does not ask again each time it is drawn. */
	private posterAsked = new Set<string>();
	/** The poster of a ticket's film, from the media server or Wikipedia. Saved at once when one film has the name; else the pages to pick from. */
	async findPoster(r: Any, take = '', list = false, auto = false): Promise<Any[] | null> {
		const a = await p2(`/bills/${encodeURIComponent(r.id)}/poster`, { body: { ...(take ? { take } : {}), ...(list ? { list } : {}), ...(auto ? { auto } : {}) }, timeout: 70_000 });
		if (a.saved) await this.refresh(true);
		return a.saved ? null : (a.found ?? []);
	}
	/** By itself, once: only a sure hit is taken, and a miss says nothing. */
	async autoPoster(r: Any) {
		const key = `${r.id}|${r.ticket?.film ?? ''}`;
		if (!r.ticket?.film || r.scanning || r.poster || this.offline || this.posterAsked.has(key)) return;
		this.posterAsked.add(key);
		await this.findPoster(r, '', false, true).catch(() => {});
	}
	itemPhotoUrl(id: string, line: number): string {
		return `${billPhoto(id)}`.replace(/\/photo$/, '') + `/items/${line - 1}/photo`;
	}
	/** Cut a photo of each item out of the bill's photo. */
	cropping = $state(false);
	async recropPhotos(id: string) {
		if (this.cropping) return;
		this.cropping = true;
		try {
			const r = await cropBill(id);
			this.toast(r.found ? `Made ${r.found} product photo${r.found === 1 ? '' : 's'} (of ${r.lines} items).` : 'No product photos found on this bill. The ones it had stay.', r.found ? 'credit' : undefined);
		} catch (e) {
			this.toast((e as Error).message, 'debit');
		} finally {
			this.cropping = false;
		}
	}
	/** Bills whose categories are being found. */
	finding = $state<string[]>([]);
	/** Find the categories of a bill and its items from their names. The bill itself stays as it is. */
	async findCategories(id: string) {
		if (this.finding.includes(id)) return;
		this.finding = [...this.finding, id];
		const name = this.receipts.find((x: Any) => x.id === id)?.merchant || 'the bill';
		try {
			await findBillCategories(id);
			for (let missed = 0; missed < 5; ) {
				await new Promise((ok) => setTimeout(ok, 3000));
				// A short break in the connection does not end the wait.
				const live = await billLive(id).then((l) => ((missed = 0), l), () => (missed++, undefined));
				if (live === undefined) continue;
				if (live?.stage === 'failed') throw new Error(live.text);
				if (live) continue;
				await this.refresh(true);
				return void this.toast(`Categories found for ${name}.`, 'credit');
			}
			throw new Error('the server does not answer');
		} catch (e) {
			this.toast(`Could not find the categories: ${(e as Error).message}`, 'debit');
		} finally {
			this.finding = this.finding.filter((x) => x !== id);
		}
	}
	/** Read a bill's photo again (the model's new reading replaces the old one). */
	async rereadReceipt(id: string, text = 'Reading the photo again.') {
		try {
			await rereadBill(id);
			this.scanning = true;
			this.jobLines = { ...this.jobLines, scan: [] };
			this.toast(text, 'credit');
			// A read takes minutes. Only this bill is asked about: to load all the data each time would hold up
			// every change that the user makes meanwhile.
			const started = Date.now();
			let asking = false;
			const tick = setInterval(async () => {
				if (asking) return;
				asking = true;
				const busy = await billLive(id).then((l) => !!l, () => true);
				asking = false;
				if (busy && Date.now() - started < 50 * 60_000) return;
				await this.refresh(true);
				const r = (this.snap?.receipts ?? []).find((x: Any) => x.id === id);
				if (r?.scanning && Date.now() - started < 50 * 60_000) return;
				clearInterval(tick);
				this.scanning = false;
				// A bill that was read before stays as it was when a new read fails.
				if (!r) return void this.toast('This bill was here twice. The other one stays. Activity can bring this one back.');
				const ok = r.readState === 'read' && !r.error;
				this.toast(ok ? 'Bill read again.' : `Reading it again failed.${r?.readState === 'read' ? ' The bill stays as it was.' : ''}`, ok ? 'credit' : 'debit');
			}, 5000);
		} catch (e) {
			if ((e as { status?: number }).status === 0) this.offline = true;
			this.toast(`Could not read it again: ${(e as Error).message}`, 'debit');
		}
	}
	/** Several photos at once: one toast for all of them. */
	async uploadReceipts(files: File[]) {
		if (files.length === 1) return void (await this.uploadReceipt(files[0]));
		const failed: string[] = [];
		const held = this.outbox.length;
		for (const f of files) if ((await this.uploadReceipt(f, undefined, true)) === null) failed.push(f.name);
		const wait = this.outbox.length - held;
		if (wait > 0 && !failed.length) this.toast(`${wait} ${wait === 1 ? 'photo waits' : 'photos wait'} on this device. They go to the server by themselves.`);
		else if (failed.length === 0) this.toast(`${files.length} photos saved. Reading them now.`, 'credit');
		else this.toast(`${failed.length} of ${files.length} photos failed: ${this.lastUploadError}`, 'debit');
	}
	/** A PDF with a password waits for it here (PdfPassword.svelte asks). */
	pdfAsk = $state.raw<{ name: string; wrong: boolean; done: (password: string | null) => void } | null>(null);
	private pdfPassword = (name: string) => (wrong: boolean) =>
		new Promise<string | null>((ok) => (this.pdfAsk = { name, wrong, done: (p) => ((this.pdfAsk = null), ok(p)) }));
	lastUploadError = '';
	/** Photos added while the server was out of reach, encrypted on this device (device.ts). */
	outbox = $state<{ id: string; error: string }[]>([]);
	/** Photos that wait under the password from before (it was changed on another device). */
	oldOut = $state(0);
	async readOutbox() {
		const ids = await device.outIds();
		this.oldOut = (await device.oldIds()).length;
		this.outbox = ids.map((id) => ({ id, error: this.outbox.find((x) => x.id === id)?.error ?? '' }));
	}
	private async holdPhoto(file: File, linkTo: string | undefined, quiet: boolean): Promise<boolean> {
		if (!(await device.keepOut(file, linkTo).catch(() => false))) return false;
		await this.readOutbox();
		if (!quiet) this.toast('No connection to the server. The photo waits on this device and goes up by itself.', '', undefined, 'photo-waits');
		return true;
	}
	private sendingOut = false;
	/** Send what waits, one by one. A photo leaves this device only when the server says it has it;
	 *  sent twice is no harm, the server knows a photo that it has. `again`: also the ones it refused. */
	async sendOutbox(again = false) {
		if (this.sendingOut || !device.ready()) return;
		this.sendingOut = true;
		let sent = 0;
		try {
			await this.readOutbox();
			for (const x of [...this.outbox]) {
				if (x.error && !again) continue;
				try {
					// Nobody links or removes it, and no other tab sends it, while it goes up.
					const d = await device.alone(async () => {
						const p = await device.outOf(x.id);
						if (!p) return null;
						const up = await uploadBill(p.file, p.about.linkTo, undefined, again ? this.pdfPassword(p.file.name) : undefined, { way: 'offline', items: splits.at[x.id]?.lines ?? looks.at[x.id]?.paper?.items });
						await device.dropOut(x.id);
						if (up.here) looks.drop(x.id);
						else looks.move(x.id, up.file);
						await splits.move(x.id, up.file);
						return up;
					});
					if (!d) continue;
					this.scanning = !!d.scanning || this.scanning;
					sent++;
				} catch (e) {
					const status = (e as { status?: number }).status ?? 0;
					// Not reached, not logged in or the vault is locked: it goes later. Refused: it stays and says why.
					if (status === 0 || status === 401 || status === 423 || status >= 500) break;
					this.outbox = this.outbox.map((o) => (o.id === x.id ? { ...o, error: (e as Error).message } : o));
				}
			}
			await this.readOutbox();
		} finally {
			this.sendingOut = false;
		}
		if (sent) this.toast(`${sent === 1 ? 'The photo that waited is' : `${sent} photos that waited are`} saved. Reading now.`, 'credit');
	}
	/** The payments with no bill yet: a first look finds the one of a photo among them. */
	paidNoBill() {
		return this.transactions.filter((t: Any) => t.amount < 0 && !this.receiptsByTxn[t.id]?.length).map((t: Any) => ({ id: t.id, date: t.date, amount: t.amount, name: M.transactionDisplayName(t, this.merchantNames) }));
	}
	/** The user picked the payment of a photo that waits; '' takes it off. */
	async linkWaiting(id: string, txn: string): Promise<boolean> {
		if (await device.alone(() => device.linkOut(id, txn))) return true;
		await this.readOutbox();
		this.toast(this.outbox.some((x) => x.id === id) ? 'This device has no room to save that.' : 'The photo is at the server now. Link it there, on Receipts.', 'debit');
		return false;
	}
	async dropWaiting(id: string) {
		await device.alone(() => device.dropOut(id));
		looks.drop(id);
		await splits.drop(id);
		await this.readOutbox();
	}
	/** The server's id of the bill; '' when the photo waits on this device; null when it failed. */
	async uploadReceipt(file: File, linkTo?: string, quiet = false): Promise<string | null> {
		const type = file.type || 'image/jpeg';
		if (this.offline && (await this.holdPhoto(file, linkTo, quiet))) return '';
		try {
			const d = await uploadBill(file.type || isPdf(file) ? file : new File([file], file.name, { type }), linkTo, undefined, this.pdfPassword(file.name));
			this.scanning = !!d.scanning;
			this.jobLines = { ...this.jobLines, scan: [] };
			if (looks.on && !d.here) looks.add(d.file, { file: async () => file, paid: () => this.paidNoBill() });
			if (quiet) return d.file ?? null;
			// Pennywise 2 links the bill to `linkTo` as it saves it: nothing to remember here.
			this.toast(
				d.other ? 'This photo is the bill of another payment already. It was not added or read again.'
				: d.here ? (linkTo ? 'This photo was here already. It is linked to this payment now.' : 'This photo is here already. Nothing was added.')
				: d.scanning
					? linkTo ? 'Photo saved and linked to this payment. Reading it now.' : 'Photo saved. Reading it now.'
					: 'Photo saved. The receipt reader is not set up, so it is not read yet.',
				'credit'
			);
			return d.file ?? null;
		} catch (e) {
			// The server could not be reached (status 0): say so on the page too, and keep the photo.
			if ((e as { status?: number }).status === 0) {
				this.offline = true;
				if (await this.holdPhoto(file, linkTo, quiet)) return '';
			}
			this.lastUploadError = (e as Error).message;
			if (!quiet) this.toast(`Upload failed: ${this.lastUploadError}`, 'debit');
			return null;
		}
	}

	// ---- drop a file on a row (RC2) ----------------------------------------

	/** Uploaded file name → the transaction it was dropped on. When the
	 *  reader has made a receipt from that file, it is linked to the row. */
	pendingLinks: Record<string, string> = {};
	private applyPendingLinks() {
		const files = Object.keys(this.pendingLinks);
		if (files.length === 0) return;
		let changed = false;
		for (const r of this.snap?.receipts ?? []) {
			const file = files.find((f) => String(r.sourcePath ?? '').endsWith(f) || String(r.storedPath ?? '').includes(f.replace(/\.\w+$/, '')));
			if (!file) continue;
			const txn = this.pendingLinks[file];
			delete this.pendingLinks[file];
			changed = true;
			if (r.state === 'unmatched') this.linkReceipt(r.id, txn);
			else if (r.transactionId !== txn) this.toast('The dropped receipt was linked to another payment by the reader. Check it in Receipts.');
		}
		if (changed) device.setSaved(PENDING_KEY, JSON.stringify(this.pendingLinks));
	}

	// ---- duplicates (TR9) and merged payees (TR16) --------------------------

	/** Payments saved twice in two wordings: keep one of each. */
	copiesLeft = $state<Any[]>([]);
	async fixCopies() {
		try {
			const r = await mergeCopies();
			const n = r?.hidden ?? 0;
			this.copiesLeft = r?.left ?? [];
			const left = this.copiesLeft.length;
			const say = [n ? `${n} ${n === 1 ? 'copy' : 'copies'} hidden` : '', left ? `${left} ${left === 1 ? 'pair needs' : 'pairs need'} your pick` : ''].filter(Boolean);
			this.toast(say.length ? `${say.join('. ')}.` : 'No copies found.', 'credit', undefined, 'copy', n ? this.back(r.cmd) : undefined);
		} catch (e) {
			this.toast(`Could not fix copies: ${(e as Error).message}`, 'debit');
		}
	}
	findingTransfers = $state(false);
	/** Find moves between the user's own accounts among all payments. */
	async findTransfers() {
		if (this.findingTransfers) return;
		this.findingTransfers = true;
		try {
			const r = await findTransfers();
			const say = [
				r.linked ? `${r.linked} transfer${r.linked === 1 ? '' : 's'} linked` : '',
				r.suggested ? `${r.suggested} to check` : '',
				r.copies ? `${r.copies} cop${r.copies === 1 ? 'y' : 'ies'} hidden` : ''
			].filter(Boolean);
			this.toast(say.length ? `${say.join(', ')}.` : 'No new transfers found.', 'credit');
		} catch (e) {
			this.toast(`Could not look for transfers: ${(e as Error).message}`, 'debit');
		} finally {
			this.findingTransfers = false;
		}
	}

	/** The user's pick for one pair: keep `keep`, hide `drop`. */
	async keepCopy(keep: string, drop: string) {
		try {
			const r = await mergeCopies(keep, drop);
			this.copiesLeft = this.copiesLeft.filter((p: Any) => ![p.a.id, p.b.id].includes(drop));
			this.toast('The copy is hidden.', 'credit', undefined, 'copy', this.back(r.cmd));
		} catch (e) {
			this.toast(`Could not hide it: ${(e as Error).message}`, 'debit');
		}
	}

	dupes: string[][] = $derived(this.snap?.dupes ?? []);
	notDuplicate(a: string, b: string) {
		this.write(['dupe-ok', a, b], (s) => ({
			...s,
			dupes: (s.dupes ?? []).filter((p: string[]) => !(p.includes(a) && p.includes(b))),
			transactions: s.transactions.map((t: Any) => (t.id === a || t.id === b ? { ...t, dupeOf: undefined } : t))
		}));
	}
	/** `of`: the user says which payment this one is a copy of. */
	async removeCopy(id: string, of?: string) {
		this.closeRow();
		const done = await this.write(of ? ['dupe-remove', id, of] : ['dupe-remove', id], (s) => ({
			...s,
			dupes: (s.dupes ?? []).filter((p: string[]) => !p.includes(id)),
			transactions: s.transactions.filter((t: Any) => t.id !== id).map((t: Any) => (t.dupeOf === id ? { ...t, dupeOf: undefined } : t))
		}));
		if (!done) return;
		const cmd = done.cmd;
		this.toast('The copy is hidden.', '', undefined, 'copy', cmd ? () => void this.write(['undo', cmd]) : undefined);
	}
	/** Treat payee `from` as payee `to`: one name, one taught category, one Top payees line. */
	async mergePayee(from: string, to: string) {
		const done = await this.write(['merchant-merge', from, to], (s) => ({
			...s,
			merchantAlias: { ...(s.merchantAlias ?? {}), [from]: to },
			transactions: s.transactions.map((t: Any) => (t.groupKey === from ? { ...t, groupKey: to, groupKeyOrig: from } : t))
		}));
		if (done) this.toast('They are one payee now.', '', undefined, 'edit', this.back(done.cmd));
	}
	unmergePayee(from: string) {
		this.write(['merchant-merge', '--undo', from], (s) => {
			const alias = { ...(s.merchantAlias ?? {}) };
			delete alias[from];
			return {
				...s,
				merchantAlias: alias,
				transactions: s.transactions.map((t: Any) => (t.groupKeyOrig === from ? { ...t, groupKey: from, groupKeyOrig: undefined } : t))
			};
		});
	}

	/** This payment paid the bill of a card; `card` is its account, '' when it is not in the list. */
	async markCardBill(id: string, card = '') {
		const done = await this.write(['card-bill', id, card]);
		if (!done) return;
		this.toast('Saved as a card bill. It does not count as spending.', 'credit', undefined, 'edit', this.back(done.cmd));
		// The row becomes a transfer and gets another id: keep it open.
		const open = this.openId === id;
		await this.refresh();
		if (open && this.openId === id && this.rows.some((r: Any) => r.id === 'self:' + id)) this.openId = 'self:' + id;
	}

	/** Money between my own accounts: not spending and not income. The other side joins it when it is here. */
	async markOwnTransfer(id: string) {
		const done = await this.write(['own-transfer', id]);
		if (!done) return;
		this.toast('Saved as a transfer between your accounts. It is not spending or income.', 'credit', undefined, 'edit', this.back(done.cmd));
		const open = this.openId === id;
		await this.refresh();
		if (open && this.openId === id && this.rows.some((r: Any) => r.id === 'self:' + id)) this.openId = 'self:' + id;
	}

	/** Money that went to UPI Lite: no other account comes for it. */
	liteTransfer(link: string) {
		return this.write(['transfer-lite', link], (s) => ({ ...s, transactions: s.transactions.map((t: Any) => (t.p2?.transferLink === link ? { ...t, transferLite: true } : t)) }));
	}
	splitTransfer(ids: string[]) {
		this.write(['transfer-split', ...ids]);
	}

	/** DI1: the rows the current filter shows, as a CSV download. */
	exportCsv() {
		const rows = this.filtered;
		if (rows.length === 0) {
			this.toast('No rows to export. Change the filters first.');
			return;
		}
		download(
			toCsv(rows, {
				name: (t) => M.transactionDisplayName(t, this.merchantNames),
				account: (t) => M.accountChipText(t, this.cardOverviews, this.accountNames),
				note: (t) => this.txnNotes[t.id] || ''
			}),
			csvFileName(rows, this.today)
		);
		this.toast(`Exported ${rows.length} rows.`, 'credit');
	}

	// ---- filter ----------------------------------------------------------

	setFilterPart(part: string, value: Any) {
		if (JSON.stringify(this.filter[part]) === JSON.stringify(value)) return;
		this.filter = M.filterWithPart(this.filter, part, value);
		this.saveFilter();
	}
	toggleAccount(key: string) {
		const list = [...this.filter.accounts];
		const at = list.indexOf(key);
		if (at === -1) list.push(key);
		else list.splice(at, 1);
		this.setFilterPart('accounts', list);
	}
	cycle(part: string, order: Any[]) {
		const at = order.indexOf(this.filter[part]);
		this.setFilterPart(part, order[(at + 1) % order.length]);
	}
	/** Opens the Transactions page with one day, a category, or the review queue. */
	showDay(date: string) {
		this.category = '';
		this.subcategory = '';
		this.filter = M.filterWithPeriod(M.defaultFilter(), date, date);
	}
	showCategory(name: string, ym: string, sub = '') {
		if (ym.startsWith('FY-')) {
			const y = Number(ym.slice(3));
			this.filter = M.filterWithPeriod(M.defaultFilter(), `${y}-04-01`, `${y + 1}-03-31`);
		} else if (ym.startsWith('R:')) {
			this.filter = M.filterWithPeriod(M.defaultFilter(), ym.slice(2, 12), ym.slice(13, 23));
		} else this.filter = M.filterWithPart(M.defaultFilter(), 'month', ym);
		this.category = name;
		this.subcategory = sub;
	}
	/** Transactions from one day to another (either may be empty: open on that side). */
	setPeriod(from: string, to: string) {
		this.filter = M.filterWithPeriod(this.filter, from, to);
		this.saveFilter();
	}
	/** Transactions of one financial year (April to March). */
	showFy(fy: string) {
		const y = Number(fy.slice(3));
		this.filter = M.filterWithPeriod(this.filter, `${y}-04-01`, `${y + 1}-03-31`);
		this.saveFilter();
	}
	showReview() {
		this.category = '';
		this.subcategory = '';
		this.filter = M.filterWithPart(M.defaultFilter(), 'tracked', 'untracked');
	}
	removeChip(id: string) {
		if (id.startsWith('cat:')) {
			const at = Number(id.slice(4));
			this.picks = this.picks.filter((_, i) => i !== at);
			return;
		}
		this.filter = id.startsWith('more:') ? removeMore(this.filter, id) : M.removeFilterPart(this.filter, id);
		this.saveFilter();
	}
	clearFilters() {
		this.category = '';
		this.subcategory = '';
		this.filter = M.defaultFilter();
		this.saveFilter();
	}
	/** Clear all in the list: the month stays, it has its own bar. */
	resetFilters() {
		const m = this.oneMonth ? this.filter.month : '';
		this.clearFilters();
		if (m) this.filter = M.filterWithPart(this.filter, 'month', m);
	}
	private saveFilter() {
		device.setSaved(FILTER_KEY, M.serializeFilter(this.filter, ''));
	}
	private filterRestored = false;
	private savedFilter: string | null = null;
	/** A filter from the URL wins over the one saved on this device. */
	useUrlFilter(filter: Any, picks: Pick[]) {
		this.filterRestored = true;
		this.filter = filter;
		this.picks = picks;
	}
	/** Once, after the accounts are known, so a saved account that no longer
	 *  exists is dropped. The search text and the month are never restored. */
	private restoreFilter() {
		if (this.filterRestored || this.transactions.length === 0) return;
		this.filterRestored = true;
		const text = this.savedFilter;
		if (!text) return;
		try {
			const f = M.restoreFilter(text, this.accountOptions);
			this.filter = { ...f, q: '', month: '', from: '', to: '' };
		} catch {
			/* old or broken value */
		}
	}

	// ---- toasts ----------------------------------------------------------

	/** `key`: a newer toast with the same key replaces the older one
	 *  (QA R1-13: "Amounts hidden" then "Amounts shown"). */
	toast(text: string, tone: Toast['tone'] = '', retry?: () => void, key?: string, undo?: () => void) {
		if (tone === 'debit') buzzResult('warn');
		else if (undo) buzzResult('success');
		const id = ++this.toastNo;
		const keep = key ? this.toasts.filter((t) => t.key !== key) : this.toasts;
		this.toasts = [...keep, { id, text, tone, retry, undo, key }];
		setTimeout(() => this.dismiss(id), retry || undo ? 8000 : 4500);
	}
	dismiss(id: number) {
		this.toasts = this.toasts.filter((t) => t.id !== id);
	}
}

export const store = new Store();
export { M };
