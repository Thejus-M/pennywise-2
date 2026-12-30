// Builds the Pennywise 1 "snapshot" (the one JSON read model every Pennywise 1
// screen draws from) out of Pennywise 2's views. Pennywise 2 stays the source
// of truth: amounts, bill states, transfers and refunds are its verdicts; this
// file only reshapes them into the fields the old screens read.

/* eslint-disable @typescript-eslint/no-explicit-any */

import { p2, P2Error, setCsrf } from './client.ts';
import { who } from '../device.ts';
import { catIconName, seedIcons, spareIcons } from './catIcons.ts';
import { billLines, itemDetail } from '../split/state.ts';
import { limitFromRest } from '../bills/pools.ts';
import { mainBill } from '../receipts/kinds.ts';

type Any = any;

const rupees = (minor: number | null | undefined) => (minor ?? 0) / 100;
/** The bank pages' money strings, which Pennywise 1's bill maths parses back. */
const money = (minor: number | null | undefined) => {
	const n = rupees(minor);
	return (n < 0 ? '- ₹' : '₹') + Math.abs(n).toFixed(2);
};

function todayIso() {
	const d = new Date();
	return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`;
}

/** Every payment, newest first, in pages of 500. */
async function allTxns(): Promise<Any[]> {
	const out: Any[] = [];
	let before = '';
	for (let page = 0; page < 200; page++) {
		const q = new URLSearchParams({ limit: '500' });
		if (before) q.set('before', before);
		const { txns } = await p2<{ txns: Any[] }>(`/views/txns?${q}`);
		out.push(...txns);
		if (txns.length < 500) break;
		const last = txns[txns.length - 1];
		before = `${last.booked_on},${last.id}`;
	}
	return out;
}

/** A part that did not load keeps what it showed before, and the page says so: an empty
 *  list would look like lost data. */
export let failedParts: string[] = [];
let lastGood: Partial<Views> = {};
let lastUser = '';
/** Goes up when a user leaves: a load that was on its way then is worth nothing. */
let turn = 0;
/** The session belongs to somebody else now (a login in another tab). */
export class OtherUser extends Error {}
/** A ticket has no question: its photo's day is the day it was paid, and it shows the day of the show. */
export function twoDays(d: Any): { printed: string; photo: string; from: 'printed' | 'photo' | ''; file: boolean } | null {
	const printed = String(d?.printed_on ?? '').slice(0, 10);
	const photo = String(d?.taken ?? '').slice(0, 10);
	// A camera clock that was never set, or runs ahead, says nothing (as in the reader).
	const day = new Date(Date.now() + 86_400_000).toISOString().slice(0, 10);
	if (!printed || !photo || photo < '2015' || photo > day || printed === photo || d.kind === 'movie' || d.kind === 'train') return null;
	return { printed, photo, file: d.taken_weak === true, from: d.date_from ?? ((d.edited ?? []).includes('date') ? 'printed' : '') };
}

/** At a log out: the next user must not see a part of this one. */
export function forgetViews() {
	lastGood = {};
	lastUser = '';
	failedParts = [];
	turn++;
}

/** Is the page showing the data of somebody else? */
export const otherThanShown = (user: string) => !!lastUser && user !== lastUser;

/** The data on the page, and the data saved on this device, belong to one user. An answer for
 *  another one (a login in another tab, or a log out that never reached the server) is refused. */
export function sameUser(user: string, first = '') {
	const want = lastUser || who() || first;
	if (!want || user === want) return;
	forgetViews();
	throw new OtherUser('The signed-in user changed.');
}

export type Views = {
	accounts: Any;
	cards: Any;
	categories: Any;
	txns: Any[];
	bills: Any;
	people: Any;
	trips: Any;
	vehicles: Any;
	recurring: Any;
	settings: Any;
	goods: Any;
	guesses: Any;
};

export async function loadViews(): Promise<Views> {
	const failed: string[] = [];
	const mine = turn;
	const soft = <T>(name: keyof Views, p: Promise<T>, fallback: T): Promise<T> =>
		p.catch((e) => {
			if (e instanceof P2Error && (e.status === 401 || e.status === 423)) throw e;
			failed.push(name);
			return (lastGood[name] as T | undefined) ?? fallback;
		});
	const today = todayIso();
	const [session, accounts, cards, categories, txns, bills, people, trips, recurring, settings, goods, guesses, vehicles] = await Promise.all([
		p2('/auth/session'),
		p2('/views/accounts'),
		soft('cards', p2(`/views/cards?today=${today}`), { cards: [] }),
		p2('/views/categories'),
		allTxns(),
		soft('bills', p2('/views/bills'), { bills: [] }),
		soft('people', p2('/views/people'), { people: [], contacts: [] }),
		soft('trips', p2(`/views/trips?today=${today}`), { trips: [], never: [] }),
		soft('recurring', p2(`/views/recurring?today=${today}`), { series: [], suggestions: [] }),
		p2('/views/settings') /* never made up: a write sends whole maps back */,
		soft('goods', p2('/views/goods'), { goods: [] }),
		soft('guesses', p2('/views/guesses'), { guesses: [] }),
		soft('vehicles', p2('/views/vehicles'), { vehicles: [] })
	]);
	const user = String(session?.username ?? '');
	// The payments come in pages: another tab can log in between two of them, so ask again at the end.
	const end = await p2('/auth/session');
	if (mine !== turn) throw new OtherUser('The signed-in user changed.');
	sameUser(user, user);
	sameUser(String(end?.username ?? ''), user);
	if (end?.csrf) setCsrf(end.csrf);
	lastUser = user;
	lastGood = { accounts, cards, categories, txns, bills, people, trips, recurring, settings, goods, guesses, vehicles };
	failedParts = failed;
	return lastGood as Views;
}

/** Pennywise 1's account type: a credit card is "credit", every other account is "checking". */
const accountType = (a: Any) => (a?.kind === 'credit_card' ? 'credit' : 'checking');
/** The bank named by the IFSC in a narration ("...-UTIB0000001-..." is Axis). */
const IFSC_BANKS: Record<string, string> = {
	HDFC: 'HDFC', UTIB: 'AXIS', SBIN: 'SBI', ICIC: 'ICICI', FDRL: 'Federal', UBIN: 'Union', IOBA: 'IOB', KKBK: 'Kotak',
	IDIB: 'Indian Bank', CNRB: 'Canara', BARB: 'Bank of Baroda', PUNB: 'PNB', YESB: 'Yes Bank', INDB: 'IndusInd',
	IBKL: 'IDBI', BKID: 'Bank of India', MAHB: 'Bank of Maharashtra', CBIN: 'Central Bank', SIBL: 'South Indian',
	KVBL: 'Karur Vysya', IDFB: 'IDFC First', AIRP: 'Airtel Payments', PYTM: 'Paytm Payments', JIOP: 'Jio Payments'
};
const otherBank = (text: string): string => {
	const up = String(text || '').toUpperCase();
	// The whole bank code; or its four letters after the name, as SBI writes them ("UPI/DR/ref/NAME/HDFC/...").
	const m = /\b([A-Z]{4})0[A-Z0-9]{6}\b/.exec(up) ?? /\bUPI\/(?:DR|CR|P2A|P2M)\/\d+\/[^/]*\/([A-Z]{4})[A-Z]*\b/.exec(up);
	return (m && IFSC_BANKS[m[1]]) || '';
};
const bankOf = (a: Any) => String(a?.institution || a?.name || 'Other').toUpperCase();

/** One card of `/views/cards` in the shape the bill screens read. The figures (owed, left of the bill, this
 *  cycle) are the server's (`pennywise_core::card`); nothing is worked out here. */
export function cardOverview(c: Any, a: Any, bank: string): { overview: Any; markedPaid: boolean } {
	const bill = c.bill ?? null;
	const page = c.bank ?? null;
	const left = c.left_minor ?? 0;
	const some = (m: number | null | undefined) => (m != null ? money(m) : '');
	const lastPay = (c.statements ?? []).find((s: Any) => s.id === bill?.statement_id)?.payments?.at(-1);
	return {
		markedPaid: !!bill?.paid_marked,
		overview: {
			accountId: c.account_id,
			last4: c.last4,
			bank,
			name: c.name || a.name,
			network: a.network ? String(a.network).toUpperCase() : '',
			total_outstanding: money(c.owed_minor),
			last_statement_amount: some(bill?.amount_minor),
			// This cycle so far, unsettled spends included: the server took them in, so none are added again.
			unbilled_purchases: money(c.cycle_minor),
			unbilled_amount: money(c.cycle_minor),
			unsettled_amount: '',
			unbilled_credits: bill?.paid_minor ? money(-bill.paid_minor) : '',
			paidSinceBill: bill?.amount_minor > 0 ? rupees(Math.min(bill.paid_minor, bill.amount_minor)) : 0,
			minimum_due: bill?.min_due_minor ? money(bill.min_due_minor) : '',
			// A mark by hand is not the bank's word: it stays in `bills`, and the figures keep the bill.
			payment_status: bill && left <= 0 ? 'PAID' : '',
			statementDate: bill?.closes_on ?? '',
			dueDate: bill?.due_on ?? '',
			billingDay: c.statement_day ?? null,
			credit_limit_total: some(c.limit_minor || limitFromRest(page?.rest?.[0], page?.rest?.[1])),
			/** The bank prints no total: the limit is worked out. */
			limitAbout: !c.limit_minor,
			/** The user may type it: the bank's page does not print it. */
			limitOwn: !page?.prints_limit,
			available_limit: some(page?.available_minor),
			last_payment_amount: some(page?.last_payment_minor ?? lastPay?.amount_minor),
			last_payment_date: page?.last_payment_minor != null ? (page.last_payment_on ?? '') : (lastPay?.booked_on ?? ''),
			p2: {
				owed: rupees(c.owed_minor),
				statementId: bill?.statement_id ?? null,
				billFrom: bill?.from ?? '',
				cycleFrom: c.cycle_from ?? '',
				cycleTo: c.cycle_to ?? '',
				cycleDue: c.cycle_due_on ?? '',
				dueDay: c.due_day ?? null,
				unreadBillOn: c.unread_bill_on ?? '',
				unsettled: page?.unsettled_minor != null ? rupees(page.unsettled_minor) : null,
				asOf: page?.as_of ?? a.reading_on ?? '',
				fetchedAt: page?.fetched_at ?? a.fetched_at ?? '',
				creditInDoubt: !!c.credit_in_doubt,
				paymentInDoubt: c.payment_in_doubt ?? '',
				difference: c.difference
					? { more: rupees(c.difference.more_minor), since: c.difference.since, canBeUnsettled: !!c.difference.can_be_unsettled }
					: null
			}
		}
	};
}

/** Accounts whose payments do not add up to the bank's own figure: a card from its page's figures, another
 *  account from its balance. By account id: how much (rupees), since when, and the key of its filter. */
export function checksOf(accounts: Any[], cards: Any[]): Record<string, Any> {
	const out: Record<string, Any> = {};
	for (const a of accounts) {
		if (a.archived) continue;
		const isCard = a.kind === 'credit_card';
		const d = isCard ? cards.find((c: Any) => c.account_id === a.id)?.difference : null;
		// Less than one rupee is rounding, as in the server's rule for cards.
		const gap = isCard ? (d?.more_minor ?? 0) : Math.abs(a.gap_minor ?? 0) >= 100 ? a.gap_minor : 0;
		if (!gap) continue;
		out[a.id] = {
			problems: 1,
			gap: rupees(gap),
			firstDate: d?.since ?? a.reading_on ?? '',
			bank: bankOf(a),
			key: `${bankOf(a)}|${accountType(a)}|${a.last4 ?? ''}`
		};
	}
	return out;
}

export type Lookups = {
	accounts: Map<string, Any>;
	cats: Map<string, Any>;
	/** "Category" or "Category › Sub" → category id. */
	catByName: Map<string, string>;
};

export function lookups(v: Views): Lookups {
	const accounts = new Map<string, Any>((v.accounts.accounts ?? []).map((a: Any) => [a.id, a]));
	const cats = new Map<string, Any>((v.categories.categories ?? []).map((c: Any) => [c.id, c]));
	const catByName = new Map<string, string>();
	for (const c of cats.values()) {
		if (c.archived) continue;
		const parent = c.parent_id ? cats.get(c.parent_id) : null;
		if (parent) catByName.set(`${parent.name}\u0000${c.name}`, c.id);
		else catByName.set(`${c.name}\u0000`, c.id);
	}
	return { accounts, cats, catByName };
}

/** A category id as Pennywise 1's two names: { category, subcategory }. */
function catNames(L: Lookups, id: string | null | undefined): { category: string; subcategory: string } {
	const c = id ? L.cats.get(id) : null;
	if (!c) return { category: '', subcategory: '' };
	const parent = c.parent_id ? L.cats.get(c.parent_id) : null;
	return parent ? { category: parent.name, subcategory: c.name } : { category: c.name, subcategory: '' };
}

const catBy = (src: string | null | undefined) => (src === 'txn' ? 'txn' : src === 'payee' || src === 'rule' ? 'payee' : src || '');

/** Both bank texts carry the same 12-digit UPI/IMPS reference. */
export const sameRef = (a: string, b: string) => {
	const refs = (s: string) => s.match(/(?<!\d)\d{12}(?!\d)/g) ?? [];
	const inB = new Set(refs(b));
	return refs(a).some((x) => inB.has(x));
};

export function buildSnapshot(v: Views): Any {
	const L = lookups(v);
	const accountList: Any[] = (v.accounts.accounts ?? []).filter((a: Any) => !a.archived || true);

	// ---- transactions --------------------------------------------------
	const vehicleOf = new Map<string, string>();
	for (const x of v.vehicles?.vehicles ?? []) for (const id of x.txns) vehicleOf.set(id, x.id);
	const tripOf = new Map<string, string>();
	const inTrip = new Map<string, Any>();
	for (const t of v.trips.trips ?? [])
		for (const x of t.txns ?? [])
			if (x.how !== 'remove') {
				tripOf.set(x.id, t.id);
				inTrip.set(x.id, x);
			}

	// A confirmed transfer whose both sides are here becomes Pennywise 1's "out>in" pair.
	const byLink = new Map<string, Any[]>();
	for (const r of v.txns) if (r.transfer && r.transfer.state !== 'rejected') byLink.set(r.transfer.id, [...(byLink.get(r.transfer.id) ?? []), r]);
	const pairOf = new Map<string, string>();
	const transfers: Any[] = [];
	for (const [linkId, rows] of byLink) {
		const out = rows.find((r) => r.amount_minor < 0);
		const inn = rows.find((r) => r.amount_minor > 0);
		if (!out || !inn || out.transfer.state !== 'linked') continue; // a suggestion is not a transfer yet
		const pid = `${out.id}>${inn.id}`;
		pairOf.set(out.id, pid);
		pairOf.set(inn.id, pid);
		transfers.push({
			id: pid,
			linkId,
			kind: out.transfer.kind,
			state: out.transfer.state,
			// The widget's words: same reference, card bill, own name.
			matchedBy: sameRef(out.text, inn.text) ? 'ref' : out.transfer.kind === 'card_bill' ? 'card' : out.transfer.source === 'user' ? 'user' : 'self',
			certainty: out.transfer.certainty,
			isNew: false,
			outBank: bankOf(L.accounts.get(out.account_id)),
			inBank: bankOf(L.accounts.get(inn.account_id))
		});
	}

	// Who owes what on each split payment (Pennywise 1's txn.split), from the People view.
	const sharesOf = new Map<string, Any[]>();
	for (const p of v.people.people ?? [])
		for (const sh of p.shares ?? [])
			sharesOf.set(sh.txn_id, [...(sharesOf.get(sh.txn_id) ?? []), { person: p.name, share: rupees(sh.amount_minor), settled: !!sh.settled_at, id: sh.id, detail: sh.detail ?? null }]);

	const txnNotes: Record<string, string> = {};
	const dupes: string[][] = [];
	const noClue = new Set<string>(v.guesses?.no_clue ?? []);
	const guessOf = new Map<string, Any>((v.guesses?.guesses ?? []).map((g: Any) => [g.txn_id, g]));
	const transactions = v.txns.map((r: Any) => {
		const a = L.accounts.get(r.account_id);
		const { category, subcategory } = catNames(L, (r.split_lines > 0 ? r.my_category_id : r.category_id) ?? r.bill_category_id);
		if (r.note) txnNotes[r.id] = r.note;
		const t: Any = {
			id: r.id,
			date: r.booked_on,
			amount: rupees(r.amount_minor),
			currency: 'INR',
			merchant: r.text,
			// No name in the narration (only a UPI id, never shown): a plain label.
			counterparty: r.name || r.payee || (r.rail === 'upi' && /@/.test(r.text) ? 'UPI payment' : ''),
			groupKey: r.payee ? `payee:${r.payee}` : `text:${r.text}`,
			note: r.remark || '',
			bank: bankOf(a),
			accountType: accountType(a),
			last4: a?.last4 ?? '',
			accountId: r.account_id,
			accountClosed: !!a?.archived,
			status: r.status,
			rail: r.rail,
			category,
			subcategory,
			categoryBy: catBy(r.cat_source),
			catSource: r.cat_source ?? '',
			flow: r.flow,
			tracked: !r.to_review,
			locked: r.locked,
			...(r.added_at ? { addedAt: Date.parse(r.added_at) } : {}),
			recurring: r.recurring,
			people: r.people,
			bills: r.bills,
			// Pennywise 2 ids, for writes that need them.
			p2: { categoryId: r.category_id, payee: r.payee, transferLink: r.transfer?.id ?? null }
		};
		// Items of its bill in several categories: my part of each.
		if (r.parts?.length > 1) t.categoryParts = r.parts.map(([c, m]: [string | null, number]) => ({ ...catNames(L, c), amount: rupees(m) }));
		// The local model's answer, while it waits for a yes or a no.
		const g = guessOf.get(r.id);
		if (g) t.ai = { ...catNames(L, g.category_id), reason: g.reason, change: g.change, suggest: g.suggest ?? null };
		else if (v.guesses?.reasons?.[r.id]) t.aiReason = v.guesses.reasons[r.id];
		else if (noClue.has(r.id)) t.noClue = true;
		// Paying a credit card bill (either side of it), for the filter.
		if (r.transfer?.kind === 'card_bill' && r.transfer.state !== 'rejected') t.cardBill = true;
		const pair = pairOf.get(r.id);
		if (pair) t.transferId = pair;
		// Moved, but the other account is not in Pennywise.
		else if (r.transfer?.state === 'linked' && !r.transfer.peer_account_id) {
			t.transferSelf = true;
			t.transferOther = otherBank(r.text);
			// UPI Lite is a small balance inside a phone app: it has no account and no statement.
			if (r.transfer.kind === 'upi_lite') t.transferLite = true;
			if (r.transfer.kind === 'card_bill') {
				// The text names the app's bank, never the card's: only the server knows the card.
				const w = r.transfer.went;
				t.transferCard = true;
				t.transferOther = w?.bank ? String(w.bank).toUpperCase() : '';
				t.transferTo = w?.last4 ?? '';
				// The user said: a card that is not in the app.
				t.transferAway = !!w?.other;
			}
		}
		if (r.refund === 'linked' || r.refund === 'suggested') {
			// Only a match that counts takes the money out of the income: a question does not.
			if (r.refund === 'linked') t.refundOf = r.refund_of || null;
			else if (r.refund_of) t.refundMaybe = r.refund_of;
			// The 1% that a card takes at a petrol pump and gives back later: part of that payment, not one of its own.
			if (t.refundOf && /(petro|fuel).*(surcharge|cashback|waiver|rebate)/i.test(r.text)) t.fuelReturn = true;
			t.refundState = r.refund === 'linked' ? 'linked' : 'suggested';
		} else if (r.refund === 'pending') t.refundState = 'pending';
		else if (r.refund === 'refunded') t.refunded = true;
		else if (r.refund === 'rejected') t.refundNot = true;
		// The server names the other payment of the pair: the mark and "Hide this copy" need it.
		if (r.dup_of) {
			t.dupeOf = r.dup_of;
			if (!dupes.some((p) => p.includes(r.id) && p.includes(r.dup_of))) dupes.push([r.id, r.dup_of]);
		}
		const shares = sharesOf.get(r.id);
		if (shares?.length) {
			const paid = -rupees(r.amount_minor);
			const others = shares.reduce((n: number, x: Any) => n + x.share, 0);
			const owed = shares.filter((x: Any) => !x.settled).reduce((n: number, x: Any) => n + x.share, 0);
			t.split = { people: shares.map(({ detail: _, ...x }: Any) => x), paid, myShare: Math.round((paid - others) * 100) / 100, owed, detail: shares[0].detail };
		}
		if (vehicleOf.has(r.id)) t.vehicleId = vehicleOf.get(r.id);
		const trip = tripOf.get(r.id);
		if (trip) {
			t.tripId = trip;
			// The server's own figures: the trip's part, and what stays everyday spending.
			const x = inTrip.get(r.id);
			if (x.my_minor != null) t.tripPart = rupees(x.my_minor);
			if (x.rest_minor > 0) t.tripRest = { amount: rupees(x.rest_minor), parts: (x.rest_by_category ?? []).map(([c, m]: [string, number]) => ({ category: catNames(L, c).category, amount: rupees(m) })) };
		}
		return t;
	});
	// Each purchase knows what came back for it.
	const txnById = new Map<string, Any>(transactions.map((t: Any) => [t.id, t]));
	for (const t of transactions) {
		const p = t.refundOf && t.amount > 0 ? txnById.get(t.refundOf) : null;
		if (!p) {
			if (t.fuelReturn) delete t.fuelReturn; // its payment is not here: a line of its own
			continue;
		}
		p.refundedBy = [...(p.refundedBy ?? []), t.id];
		p.refundedAmount = Math.round(((p.refundedAmount ?? 0) + t.amount) * 100) / 100;
		if (t.fuelReturn) p.fuelBack = Math.round(((p.fuelBack ?? 0) + t.amount) * 100) / 100;
		else if (p.refundState !== 'pending') p.refundState = p.refundedAmount >= -p.amount - 0.005 ? 'full' : 'partial';
	}

	// ---- accounts, balances and cards -------------------------------------
	const accountNames: Record<string, string> = {};
	const balances: Any[] = [];
	const lastFetched: Record<string, string> = {};
	const locks: Record<string, string> = {};
	for (const a of accountList) {
		if (a.last4) accountNames[a.last4] = bareName(a.name, a.last4);
		const bank = bankOf(a);
		if (a.fetched_at && (!lastFetched[bank] || a.fetched_at > lastFetched[bank])) lastFetched[bank] = a.fetched_at;
		if (a.lock?.up_to) locks[a.id] = a.lock.up_to;
		if (a.kind === 'credit_card' || a.archived) continue;
		balances.push({
			accountId: a.id,
			bank,
			accountType: 'checking',
			last4: a.last4 ?? '',
			name: a.name,
			kind: a.kind,
			balance: rupees(a.balance_minor),
			asOf: a.last_txn_on
		});
	}

	// Running balance after each payment, worked out back from today's balance
	// (newest first), so the 90-day balance line has its points. Marked as
	// worked out, not read from a statement.
	{
		const left = new Map<string, number>();
		for (const b of balances) left.set(b.accountId, Math.round(b.balance * 100));
		const order = [...transactions].sort((a: Any, b: Any) => (a.date < b.date ? 1 : a.date > b.date ? -1 : 0));
		for (const t of order) {
			const now = left.get(t.accountId);
			if (now === undefined || t.status === 'pending') continue;
			t.balance = now / 100;
			t.balanceDerived = true;
			left.set(t.accountId, now - Math.round(t.amount * 100));
		}
	}

	const bills: Record<string, Any> = {};
	const cardOverviews: Any[] = [];
	for (const c of v.cards.cards ?? []) {
		const a = L.accounts.get(c.account_id);
		if (!a || a.archived) continue;
		const { overview, markedPaid } = cardOverview(c, a, bankOf(a));
		overview.sharesLimit = (v.settings.settings?.['card.one_limit'] ?? {})[c.account_id];
		cardOverviews.push(overview);
		if (markedPaid) bills[c.account_id] = { markedPaid: true };
	}
	const balanceChecks = checksOf(accountList, v.cards.cards ?? []);

	// ---- categories --------------------------------------------------------
	const cats: Any[] = v.categories.categories ?? [];
	// Each one its own icon: the seed's, or its own pick, or a spare nobody uses.
	const ownIcon = (c: Any) => catIconName(c.icon, c.key);
	const spare = spareIcons([...Object.values(seedIcons()), ...cats.map(ownIcon).filter(Boolean)]);
	const iconOf = (c: Any) => ownIcon(c) || spare();
	const receiptCategories = cats
		.filter((c) => !c.parent_id && !c.archived)
		.sort((a, b) => a.sort - b.sort)
		.map((c) => {
			const subs = cats.filter((s) => s.parent_id === c.id && !s.archived).sort((a, b) => a.sort - b.sort);
			const subIcons: Record<string, string> = {};
			for (const s of subs) subIcons[s.name] = iconOf(s);
			return {
				id: c.id,
				name: c.name,
				type: c.flow === 'income' ? 'income' : c.flow === 'transfer' ? 'balance' : 'expense',
				color: c.color,
				icon: iconOf(c),
				subcategories: subs.map((s) => s.name),
				subIcons
			};
		});

	// ---- receipts (Pennywise 2 "bills") -------------------------------------
	const receipts = (v.bills.bills ?? []).map((b: Any) => {
		const d = b.details ?? {};
		const txnId = typeof b.txn === 'string' ? b.txn : (b.txn?.id ?? null);
		const state =
			b.state === 'reading' || b.state === 'queued'
				? 'unmatched'
				: b.link_state === 'linked'
					? 'linked'
					: b.filed_as === 'cash'
						? 'cash'
						: b.filed_as === 'ignored'
							? 'ignored'
							: 'unmatched';
		// A bill typed by hand in the old Pennywise came with a blank picture.
		const hasPhoto = b.source !== 'manual' && !(d.manual === true && d.source === 'widget');
		return {
			id: b.id,
			date: b.bill_on ?? (b.created_at ?? '').slice(0, 10),
			merchant: b.merchant ?? '',
			title: d.title ?? '',
			// What the reader found beside the items; `details` is the stored bill, for edits (bill-patch.ts).
			time: d.time ?? '',
			platform: d.platform ?? '',
			orderId: d.order_id ?? '',
			invoiceNo: d.invoice_no ?? '',
			paymentMethod: d.payment_method ?? '',
			saved: d.saved ?? null,
			warnings: Array.isArray(d.warnings) ? d.warnings : [],
			details: d,
			needsReview: b.state === 'failed' || b.link_state === 'suggested',
			total: b.total_minor != null ? rupees(b.total_minor) : netPay(d),
			tax: b.tax_minor != null ? rupees(b.tax_minor) : null,
			taxTotal: b.tax_minor != null ? rupees(b.tax_minor) : null,
			state,
			linkState: b.link_state,
			readState: b.state,
			scanning: b.state === 'reading' || b.state === 'queued',
			error: b.error,
			transactionId: state === 'linked' ? txnId : null,
			suggestedTxn: b.link_state === 'suggested' ? txnId : null,
			// Pennywise 1's shape: { category, subcategory } or null.
			category: d.category?.category ? { category: d.category.category, subcategory: d.category.subcategory ?? '' } : null,
			// bill.assign's picks by line: who shares the item and the category of my part.
			assign: Object.fromEntries(
				(Array.isArray(d.assign) ? d.assign : []).map((p: Any) => {
					const c = catNames(L, p.category_id);
					return [Number(p.line) + 1, { category: c.category, subcategory: c.subcategory, people: (p.people ?? []).map(String), me: p.me !== false, ...(p.mode ? { mode: String(p.mode), values: { ...p.values } } : {}) }];
				})
			),
			// Picks kept on a bill whose payment has not come from the bank yet.
			assignPending: d.assign_pending === true,
			// The whole bill split at once: { mode, people, values }.
			assignWhole: d.assign_whole ?? null,
			// How tax on top of the items is shared.
			assignExtras: d.assign_extras === 'equal' ? 'equal' : 'percent',
			// bill.plan: the payment's category, trip and note, set on the bill.
			plan: d.plan
				? { ...catNames(L, d.plan.category_id), tripId: d.plan.trip_id ?? null, note: d.plan.note ?? '' }
				: null,
			// The other photos of this bill, in order: { id, kind, state, error }.
			pages: b.pages ?? [],
			/** The photo that the film's poster was cut from. */
			poster: b.poster ?? null,
			posterV: b.poster_v ?? null,
			...billRows(b, d, rupees),
			...kindBlocks(d),
			kindSure: d.kind_sure !== false || !!d.kind_set,
			facts: b.facts ?? null,
			/** The day printed on it and the day of the photo, when they are not the same day. */
			days: twoDays(d),
			imageSaved: hasPhoto,
			storedPath: hasPhoto ? b.id : '',
			thumbPath: hasPhoto ? b.id : ''
		};
	});

	// Who had which item of each split, for the bill, the splitter and sharing.
	const linked: Record<string, Any[]> = {};
	for (const r of receipts) if (r.transactionId) (linked[r.transactionId] ??= []).push(r);
	const billOf = new Map<string, Any>(Object.entries(linked).map(([id, list]) => [id, mainBill(list)]));
	for (const t of transactions) {
		if (!t.split) continue;
		const bill = billOf.get(t.id) ?? null;
		t.split.detail = itemDetail(t.split.detail, t.split.people, bill?.assign ?? null, billLines(bill, t.split.paid), t.split.paid);
	}

	// ---- people, groups, trips, recurring ------------------------------------
	const people = (v.people.people ?? []).map((p: Any) => ({
		id: p.id,
		name: p.name,
		source: 'manual',
		count: (p.shares ?? []).length,
		lastDate: (p.shares ?? []).map((s: Any) => s.booked_on).sort().pop() ?? '',
		owes: rupees(p.owes_minor),
		also: p.also ?? [],
		// Their parts, open ones first.
		parts: (p.shares ?? []).map((s: Any) => ({ id: s.id, txn: s.txn_id, date: s.booked_on, text: s.text, amount: rupees(s.amount_minor), of: rupees(s.paid_minor), settled: s.settled_at ?? '', credit: s.settled_txn_id ?? '' }))
	}));
	// Persons of my bank payments that no split has yet: names to pick from.
	const contacts = (v.people.contacts ?? [])
		.filter((c: Any) => !c.person_id)
		.map((c: Any) => ({ name: c.name, count: c.payments, lastDate: c.last_on, maybeShop: !!c.maybe_shop, out: rupees(c.out_minor), in: rupees(c.in_minor) }));
	const groups = Array.isArray(v.settings.settings?.['split.groups']) ? v.settings.settings['split.groups'] : [];

	const today = todayIso();
	// Budgets per trip category live in one setting: { tripId: { category: rupees } }.
	const catBudgets: Record<string, Record<string, number>> = (v.settings.settings?.['trip.category_budgets'] ?? {}) as Any;
	const trips = (v.trips.trips ?? []).map((t: Any) => {
		const p = t.progress ?? {};
		const costs = new Set<string>(t.cost_categories ?? []);
		// One tile per top-level category; the server gives them by category id.
		const cats = new Map<string, { category: string; amount: number; kind: string; budget: number | null }>();
		for (const [cid, m] of (t.by_category ?? []) as [string, number][]) {
			const name = catNames(L, cid).category || 'Uncategorized';
			const c = cats.get(name) ?? { category: name, amount: 0, kind: 'also', budget: catBudgets[t.id]?.[name] ?? null };
			c.amount += rupees(m);
			if (costs.has(cid)) c.kind = 'trip';
			cats.set(name, c);
		}
		// A budget set for a category with nothing spent yet still shows.
		for (const [name, b] of Object.entries(catBudgets[t.id] ?? {}))
			if (!cats.has(name)) cats.set(name, { category: name, amount: 0, kind: 'trip', budget: b });
		const byCategory = [...cats.values()].sort((a, b) => b.amount - a.amount);
		const kept = (t.txns ?? []).filter((x: Any) => x.how !== 'remove');
		return {
			id: t.id,
			name: t.name,
			place: t.place ?? '',
			start: t.start_on,
			end: t.end_on,
			budget: t.budget_minor != null ? rupees(t.budget_minor) : null,
			ownBudget: t.budget_minor != null ? rupees(t.budget_minor) : null,
			note: t.note ?? '',
			total: rupees(t.spent_minor),
			spent: rupees(t.spent_minor),
			friends: rupees(t.friends_minor ?? 0),
			count: kept.length,
			status: p.status ?? 'planned',
			days: p.days ?? 1,
			dayOf: p.day_of ?? 0,
			daysLeft: p.days_left ?? 0,
			startsIn: p.starts_in ?? 0,
			left: p.left_minor != null ? rupees(p.left_minor) : 0,
			overBudget: !!p.over_budget,
			perDayLeft: rupees(p.per_day_left_minor ?? 0),
			perDaySpent: rupees(p.per_day_spent_minor ?? 0),
			byCategory,
			alsoTotal: byCategory.filter((c) => c.kind !== 'trip').reduce((a, c) => a + c.amount, 0),
			leftOut: (t.txns ?? []).filter((x: Any) => x.how === 'remove').map((x: Any) => ({ id: x.id, reason: 'Taken out by you' })),
			txnIds: kept.map((x: Any) => x.id)
		};
	});
	const tripNever = [...new Set<string>((v.trips.never ?? []).map((id: string) => catNames(L, id).category).filter(Boolean))];
	const tripCountsRecurring = v.settings.settings?.['trip.count_recurring'] === true;

	// Pennywise 1's recurring rows: title, account, next, every/unit, state, paidOn, inDays, lastPaid.
	const EVERY: Record<string, [number, string]> = { weekly: [1, 'week'], monthly: [1, 'month'], quarterly: [3, 'month'], yearly: [1, 'year'] };
	const recurring = (v.recurring.series ?? []).map((s: Any) => {
		const acc = accountList.find((a: Any) => a.id === s.account_id);
		const last = [...(s.hits ?? [])].map((h: Any) => h.booked_on).sort().at(-1) ?? null;
		const [every, unit] = EVERY[s.cadence] ?? [1, 'month'];
		const state = s.state === 'not_started' ? 'due' : s.state;
		const inDays = Number(s.in_days) || 0;
		return {
			id: s.id,
			title: s.name,
			name: s.name,
			account: acc ? `${bareName(acc.name, acc.last4)}${acc.last4 ? ' ••' + acc.last4 : ''}` : '',
			amount: Math.abs(rupees(s.amount_minor)),
			/** Money that goes out (a bill), or money that comes in (a salary). */
			out: s.amount_minor < 0,
			perMonth: Math.abs(rupees(s.monthly_minor ?? 0)),
			/** The last payment, when it is not near the usual amount. */
			lastAmount: s.changed_minor ? Math.abs(rupees(s.amount_minor + s.changed_minor)) : null,
			missedOn: s.missed_on ?? null,
			hits: (s.hits ?? []).map((h: Any) => ({ id: h.txn_id, date: h.booked_on, amount: Math.abs(rupees(h.amount_minor)) })),
			asks: (s.asks ?? []).map((a: Any) => ({ due: a.due_on, ids: a.txn_ids ?? [] })),
			...catNames(L, s.category_id),
			/** What recurring.update sends back whole. */
			p2: { kind: s.kind, payee_id: s.payee_id, account_id: s.account_id, category_id: s.category_id, amount_minor: s.amount_minor, tolerance_pct: s.tolerance_pct, cadence: s.cadence, start_on: s.start_on, note: s.note },
			cadence: s.cadence,
			every,
			unit,
			active: !s.ended_on && state !== 'ended',
			state,
			next: state === 'paid' ? s.next_on : (s.due_on ?? s.next_on),
			inDays: state === 'due' ? Math.max(0, inDays) : inDays,
			lateDays: state === 'late' ? Math.abs(inDays) : 0,
			paidOn: state === 'paid' ? last : null,
			lastPaid: last,
			nextOn: s.next_on,
			dueOn: s.due_on
		};
	});

	/** Payees that come back by themselves and are not in the list yet: monthly and longer first. */
	const recurringFound = (v.recurring.suggestions ?? [])
		.map((g: Any) => ({ payeeId: g.payee_id, name: g.name, amount: Math.abs(rupees(g.amount_minor)), out: g.amount_minor < 0, cadence: g.cadence, count: g.count, last: g.last_on, next: g.next_on, ...catNames(L, g.category_id), p2: { payee_id: g.payee_id, account_id: g.account_id, category_id: g.category_id, amount_minor: g.amount_minor, cadence: g.cadence, start_on: g.last_on } }))
		.sort((a: Any, b: Any) => Number(a.cadence === 'weekly') - Number(b.cadence === 'weekly') || b.amount - a.amount);

	return {
		source: 'pennywise-2',
		transactions,
		transfers,
		txnNotes,
		merchantNames: {},
		accountNames,
		balances,
		balanceChecks,
		locks,
		lastFetched,
		cardOverviews,
		bills,
		receiptCategories,
		receipts,
		sameOrder: v.bills.same_order ?? [],
		photoTurns: v.bills.turns ?? {},
		ai: { fresh: v.guesses?.fresh ?? 0, newest: v.guesses?.newest ?? '', ready: !!v.guesses?.ready },
		deliveries: (v.bills.deliveries ?? []).map((d: Any) => ({
			txnId: d.txn_id,
			billId: d.bill_id,
			state: d.state,
			dueOn: d.due_on,
			ask: d.ask,
			byUser: d.by_user,
			name: d.name || 'An order',
			boughtOn: d.bought_on,
			amount: d.amount_minor != null ? rupees(d.amount_minor) : null
		})),
		goods: goodsOf(v),
		people,
		contacts,
		groups,
		trips,
		tripNever,
		vehicles: v.vehicles?.vehicles ?? [],
		/** Petrol returns that one tap puts in their payments. */
		fuelReturns: v.vehicles?.returns_open ?? 0,
		/** Whose data this is: parts of it are never mixed with another user's. */
		owner: lastUser,
		failed: failedParts,
		tripCountsRecurring,
		recurring,
		recurringFound,
		dupes
	};
}

/** Pennywise 2's items (one per name, a price per purchase) in Pennywise 1's shape:
 *  history points, per-shop figures and the cheapest shop. Prices are per base unit. */
function goodsOf(v: Views): Any[] {
	const bills = new Map<string, Any>((v.bills.bills ?? []).map((b: Any) => [b.id, b]));
	const joins = Object.entries((v.settings.settings?.['goods.merge'] ?? {}) as Record<string, string>);
	// The same item twice on one bill: the first price is the first such line, the next one the next.
	const taken = new Set<string>();
	return (v.goods.goods ?? []).map((g: Any) => {
		const shopNames: Record<string, string> = {};
		const history = (g.prices ?? []).map((p: Any) => {
			const shop = String(p.shop ?? 'unknown').trim().toLowerCase();
			shopNames[shop] = p.shop ?? 'Unknown';
			const price = rupees(p.unit_minor);
			const amount = p.amount_minor == null ? null : rupees(p.amount_minor);
			const items: Any[] = bills.get(p.bill_id)?.details?.items ?? [];
			const line = items.findIndex((it: Any, i: number) => (it.description ?? it.name) === p.printed && !taken.has(`${p.bill_id}:${i}`)) + 1;
			if (line) taken.add(`${p.bill_id}:${line - 1}`);
			return { shop, date: p.date ?? null, price, receipt: p.bill_id, line: line || 1, qty: amount != null && price ? amount / price : null, amount };
		});
		history.sort((a: Any, b: Any) => String(a.date ?? '').localeCompare(String(b.date ?? '')));
		const byShop = new Map<string, Any[]>();
		for (const h of history) byShop.set(h.shop, [...(byShop.get(h.shop) ?? []), h]);
		const shops = [...byShop].map(([shop, hs]) => {
			const ps = hs.map((h: Any) => h.price);
			const last = hs.at(-1);
			return { shop, count: hs.length, avg: ps.reduce((a: number, x: number) => a + x, 0) / ps.length, min: Math.min(...ps), max: Math.max(...ps), last: last.price, lastDate: last.date };
		});
		const cheapest = shops.length ? shops.reduce((a, b) => (b.avg < a.avg ? b : a)) : null;
		const last = history.at(-1);
		const ps = history.map((h: Any) => h.price);
		return {
			key: g.key,
			name: g.name,
			joined: joins.filter(([, to]) => to === g.key).map(([from]) => from),
			category: g.category ?? null,
			unit: g.prices?.[0]?.unit ?? null,
			cheapest: cheapest?.shop ?? null,
			cheapestPrice: cheapest?.avg ?? null,
			lastPrice: last?.price ?? 0,
			lastDate: last?.date ?? null,
			lastShop: last?.shop ?? null,
			firstDate: history[0]?.date ?? null,
			count: history.length,
			min: ps.length ? Math.min(...ps) : 0,
			max: ps.length ? Math.max(...ps) : 0,
			totalSpend: rupees(g.spent_minor),
			totalQty: history.every((h: Any) => h.qty != null) ? history.reduce((a: number, h: Any) => a + h.qty, 0) : null,
			shops,
			history,
			shopNames
		};
	});
}

/** An account name without the last 4 digits at its end (the label adds them once). */
function bareName(name: string | null | undefined, last4: string | null | undefined): string {
	const n = String(name ?? '');
	if (!last4) return n;
	return n.replace(new RegExp(`\\s*(?:••|\\*+|x+|X+)?\\s*${last4}\\s*$`), '').trim();
}

/** The fees a bill shows, each with its place in the stored list (`index`): the
 *  server leaves out a charge of nothing that is not marked free. */
const feesShown = (d: Any): Any[] =>
	(Array.isArray(d.fees) ? d.fees : [])
		.map((f: Any, index: number) => ({ ...f, index }))
		.filter((f: Any) => f.waived || Math.round(Number(f.amount) * 100));
const feeMore = (f: Any) => (f ? { index: f.index, ...(f.original != null ? { original: Number(f.original) } : {}) } : {});

/** The parts of a stored item that have no column of their own: GST rate and
 *  which product photo it has, once items were removed (`photo_line`, 0-based; -1: none). */
function itemMore(x: Any): Any {
	const out: Any = {};
	if (x?.gst_rate != null) out.gstRate = Number(x.gst_rate);
	if (x?.photo_line != null) {
		out.photoLine = Number(x.photo_line) + 1;
		out.photo = out.photoLine > 0;
	}
	return out;
}

/** The picture of an item that is not under its own line: cut after the item moved
 *  (`photo_no`), or cut from another photo of this bill (that photo's id and line). */
function itemPhoto(x: Any, photoLine: number | null): Any {
	if (x.photo_no != null) return { photo: true, photoLine: x.photo_no + 1 };
	if (x.page_photo && (photoLine == null ? !x.photo : photoLine < 0)) return { photo: true, photoId: x.page_photo.id, photoLine: x.page_photo.line + 1 };
	return {};
}

/** The fields of a bill that is not a shop's: one block for each kind (receipts/kinds.ts). */
export const kindBlocks = (d: Any) => ({ kind: d.kind ?? 'bill', upi: d.upi ?? null, salary: d.salary ?? null, ticket: d.ticket ?? null, trip: d.trip ?? null, fuel: d.fuel ?? null });
/** A salary slip has no total; what it paid is its net. */
export const netPay = (d: Any): number | null => (d.kind === 'salary' && d.salary?.net != null ? d.salary.net / 100 : null);

/** One shape for a bill's items and charges, from the rows the server sends (d_bill_item, d_bill_charge).
 *  A server that sends no rows yet (an older one) falls back to the bill's JSON. */
export function billRows(b: Any, d: Any, rupees: (m: number) => number): Any {
	const r = (m: number | null | undefined) => (m == null ? null : rupees(m));
	if (!Array.isArray(b.items) || (!b.items.length && (d.items ?? []).length)) {
		return {
			items: (d.items ?? []).map((x: Any, i: number) => ({
				line: i + 1, name: x.description ?? x.name ?? '', description: x.description ?? x.name ?? '', amount: x.amount ?? 0,
				qty: x.qty ?? null, rate: x.rate ?? null, unit: x.unit ?? '', original: x.original,
				category: x.category?.category ?? '', subcategory: x.category?.subcategory ?? '',
				...itemMore(x)
			})),
			fees: feesShown(d), taxes: d.taxes ?? [], discount: d.discount ?? 0, roundOff: d.round_off ?? d.roundOff ?? 0,
			subtotal: d.subtotal ?? null, printedTotal: d.printed_total ?? null
		};
	}
	const ch: Any[] = b.charges ?? [];
	const taxes: Any[] = [];
	let plainTax = 0;
	for (const c of ch.filter((x) => x.kind === 'tax')) {
		if (c.rate_bps == null && c.label === 'GST') {
			plainTax += rupees(c.amount_minor);
			continue;
		}
		const rate = c.rate_bps == null ? 0 : c.rate_bps / 100;
		let slab = taxes.find((t) => t.rate === rate && t[c.label.toLowerCase()] == null);
		if (!slab) taxes.push((slab = { rate }));
		slab[c.label.toLowerCase()] = rupees(c.amount_minor);
	}
	return {
		items: b.items.map((x: Any) => ({
			line: x.line + 1,
			name: x.name,
			description: x.name,
			amount: r(x.amount_minor) ?? 0,
			qty: x.qty_e6 == null ? null : x.qty_e6 / 1e6,
			rate: r(x.rate_minor),
			unit: x.unit ?? '',
			original: d.items?.[x.line]?.original,
			category: x.category ?? '',
			subcategory: x.subcategory ?? '',
			photo: !!x.photo || !!x.page_photo,
			...itemMore(d.items?.[x.line]),
			...itemPhoto(x, d.items?.[x.line]?.photo_line ?? null)
		})),
		fees: ch.filter((x) => x.kind === 'fee').map((x, i) => ({ label: x.label, amount: rupees(x.amount_minor), waived: !!x.waived, line: i, ...feeMore(feesShown(d)[i]) })),
		taxes,
		tax: plainTax || undefined,
		discount: Math.abs(rupees(ch.filter((x) => x.kind === 'discount').reduce((a, x) => a + x.amount_minor, 0))),
		roundOff: rupees(ch.filter((x) => x.kind === 'round').reduce((a, x) => a + x.amount_minor, 0)),
		subtotal: d.subtotal ?? null,
		printedTotal: d.printed_total ?? null
	};
}
