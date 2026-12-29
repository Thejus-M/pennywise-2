// Every detail line of one credit card, as label/value pairs (empty ones
// left out). Shared by the phone BILLS section and the Bills page.
import * as M from '#lib/model/widget.js';

/* eslint-disable @typescript-eslint/no-explicit-any */
const money = (n: number) => '₹' + M.formatGrouped(n);

const MONTHS: Record<string, string> = { jan: '01', feb: '02', mar: '03', apr: '04', may: '05', jun: '06', jul: '07', aug: '08', sep: '09', oct: '10', nov: '11', dec: '12' };

/** A bank's money text ("₹ 11847.06", "- ₹3,610.00") in our format; "" stays "". */
export function fmtMoney(text: string): string {
	if (!text || !/\d/.test(text)) return text || '';
	const v = M.parseCurrencyString(text);
	if (!Number.isFinite(v)) return text;
	return (v < 0 ? '-' : '') + money(Math.abs(v));
}

/** "30th Oct 2026", "06 Nov 2026", "2026-11-06" → "30-Oct" (our one date format); else unchanged. */
export function fmtDate(text: string): string {
	if (/^\d{4}-\d{2}-\d{2}$/.test(text || '')) return M.formatDate(text);
	const m = /(\d{1,2})(?:st|nd|rd|th)?\s+([A-Za-z]{3})[a-z]*\.?,?\s+(\d{4})/.exec(text || '');
	if (!m || !MONTHS[m[2].toLowerCase()]) return text || '';
	return M.formatDate(`${m[3]}-${MONTHS[m[2].toLowerCase()]}-${m[1].padStart(2, '0')}`);
}

/** Cleans a line from the bill maths: raw "₹ 412.35" and "06 Nov 2026" in our formats. */
export function tidy(text: string): string {
	return String(text || '')
		.replace(/(?:-\s?)?₹\s?-?\s?[\d,]+(?:\.\d+)?/g, (x) => fmtMoney(x))
		.replace(/\b\d{4}-\d{2}-\d{2}\b/g, (x) => fmtDate(x))
		.replace(/\d{1,2}(?:st|nd|rd|th)?\s+[A-Za-z]{3}[a-z]*\.?,?\s+\d{4}/g, (x) => fmtDate(x));
}

const span = (from: string, to: string) => (from && to ? `${M.formatDate(from)} to ${M.formatDate(to)}` : '');
const inDays = (iso: string) => {
	const n = M.daysUntil(iso);
	return n <= 0 ? 'today' : n === 1 ? 'tomorrow' : `in ${n} days`;
};

/** The days people ask for first: which days the bill covers, when to pay, which days run now. */
export function billDays(c: any): { k: string; v: string }[] {
	const p = c.p2 ?? {};
	const owing = M.billParts(c).payNow > 0;
	const cc = M.cycleClose(c);
	const closed = c.statementDate || (cc.known ? cc.lastClosed : '');
	const next = p.cycleTo || (cc.known ? cc.closesOn : '');
	return [
		{ k: 'Last bill', v: span(p.billFrom, c.statementDate) || (closed ? 'closed ' + M.formatDate(closed) : '') },
		// A paid bill has no "due today" (QA R1-6), but its day is still known.
		{ k: 'Pay by', v: c.dueDate ? M.formatDate(c.dueDate) + (owing ? '  ·  ' + M.dueCountdown(c.dueDate) : '') : '' },
		{ k: 'This cycle', v: span(p.cycleFrom, p.cycleTo) },
		{ k: 'Next bill closes', v: next ? M.formatDate(next) + '  ·  ' + inDays(next) : '' },
		{ k: 'Next bill due', v: p.cycleDue ? M.formatDate(p.cycleDue) : '' }
	].filter((r) => r.v);
}

export function billDetails(c: any, pools: any[]): { k: string; v: string }[] {
	const parts = M.billParts(c);
	const p = c.p2 ?? {};
	const pool = pools.find((p: any) => (p.members ?? []).some((m: any) => m.accountId === c.accountId));
	const rows = [
		{ k: 'Bill amount', v: parts.hasBreakdown ? fmtMoney(c.last_statement_amount) : '' },
		{ k: 'Minimum due', v: parts.payNow > 0 ? fmtMoney(c.minimum_due || '') : '' },
		{
			k: 'Paid so far',
			v: parts.paidIn > 0 ? money(parts.paidIn) : M.parseCurrencyString(c.credited_this_cycle) !== 0 ? fmtMoney(c.credited_this_cycle) : ''
		},
		{
			k: 'Paid, bank not updated',
			v: parts.awaiting ? money(parts.awaitingAmount) + (parts.awaitingDate ? '  ·  ' + M.formatShortDate(parts.awaitingDate, true) : '') : ''
		},
		{ k: 'Left to pay', v: parts.payNow > 0 ? money(parts.payNow) : '' },
		{ k: 'In credit', v: parts.inCredit ? money(Math.abs(parts.payNow)) : '' },
		{ k: 'New spend this cycle', v: parts.nextBill >= 0.005 ? money(parts.nextBill) : '' },
		// Under one rupee is a rounding rest of the bank's page, not a spend.
		{ k: 'Not settled yet', v: Math.abs(p.unsettled ?? 0) >= 1 ? fmtMoney(p.unsettled < 0 ? '- ₹' + -p.unsettled : '₹' + p.unsettled) : '' },
		{ k: 'Total owed now', v: fmtMoney(c.total_outstanding) },
		{
			k: 'Limit',
			v:
				fmtMoney(c.credit_limit_total || '') +
				(c.credit_limit_total && pool && pool.cards > 1
					? `  ·  shared with ${pool.cards - 1} other card${pool.cards > 2 ? 's' : ''}`
					: '')
		},
		{ k: 'Limit used', v: pool && pool.limit > 0 ? money(pool.used) : '' },
		{ k: 'Limit available', v: pool?.how ? money(pool.available) : fmtMoney(c.available_limit || '') },
		{ k: 'Last payment', v: fmtMoney(c.last_payment_amount || '') + (c.last_payment_date ? '  ·  ' + fmtDate(c.last_payment_date) : '') },
		{ k: 'Status', v: String(c.payment_status || '').toLowerCase().replace(/^./, (x: string) => x.toUpperCase()) }
	];
	return rows.filter((r) => r.v);
}

/** The bank's own total against the payments, in plain words; '' when they agree. */
export function differenceText(c: any): string {
	const d = c?.p2?.difference;
	if (!d) return '';
	const by = money(Math.abs(d.more));
	return d.more > 0 ? `${c.bank} says ${by} more than the payments here.` : `The payments here are ${by} more than ${c.bank} says.`;
}
/** The likely reason, in one line. SBI's total and its list of payments do not change on the same day. */
export function differenceWhy(c: any): string {
	const d = c?.p2?.difference;
	if (!d) return '';
	if (c.bank === 'SBI') return 'SBI often updates late. The larger amount is shown.';
	if (d.canBeUnsettled) return 'A payment is not settled yet, or is missing.';
	return d.more > 0 ? 'A payment may be missing.' : 'A payment may be here twice, or a refund is missing.';
}

/** Notes about payments from other accounts that the bank's own page does not settle: [what, why] each. */
export function paymentNotes(c: any): [string, string][] {
	const out: [string, string][] = [];
	const [on, read] = [c?.p2?.paymentInDoubt, c?.p2?.fetchedAt || c?.p2?.asOf];
	if (on) out.push([`This is ${c.bank}'s total${read ? ' of ' + M.formatDate(String(read).slice(0, 10)) : ''}.`, `Your payment of ${M.formatDate(on)} may not be in it. The next fetch tells.`]);
	if (c?.p2?.creditInDoubt) out.push(['This bill looks paid twice.', `${c.bank} does not show the second payment yet.`]);
	return out;
}

/** A bill that closed after the last fetch: its amount is not known, so it is said, not guessed. */
export function unreadText(c: any): string {
	const on = c?.p2?.unreadBillOn;
	return on ? `The bill of ${M.formatDate(on)} is not read yet. Fetch ${c.bank} to see it.` : '';
}

/** The widget's bill row view, plus the part-paid state (BC2): money paid
 *  into the card since the bill that does not cover all of it yet. The
 *  row then says "₹X of ₹Y paid" and how much is left, and the pill reads
 *  PART PAID (OVERDUE stays once the due day has passed). */
export function billView(c: any, markedPaid: boolean, today = M.todayIso()) {
	const v = M.billRowView(c, markedPaid);
	const p = M.billParts(c);
	if (p.payNow === 0 && !p.awaiting) {
		// The widget's words for a card with nothing to pay: when the next bill comes.
		const next = c.p2?.cycleTo ? 'next bill ' + M.formatDate(c.p2.cycleTo) : '';
		if (!c.last_statement_amount && c.p2) return { ...v, pill: 'NO BILL YET', pillTone: 'muted', line2: next, partPaid: null };
		if (next) v.line2 = [v.line2, next].filter(Boolean).join(' · ');
	}
	const paid = Number(c?.paidSinceBill) || 0;
	if (markedPaid || p.awaiting || p.inCredit || p.payNow <= 0 || paid <= 0) return { ...v, partPaid: null };
	const total = paid + p.payNow;
	const overdue = !!c.dueDate && c.dueDate < today;
	return {
		...v,
		pill: overdue ? 'OVERDUE' : 'PART PAID',
		pillTone: overdue ? 'debit' : 'pending',
		line2: `${money(paid)} of ${money(total)} paid · ${money(p.payNow)} left` + (v.line2 ? ' · ' + v.line2 : ''),
		partPaid: { paid, total, left: p.payNow }
	};
}

/** What the next bill has so far: this cycle's spend, as the widget counts it. Null when there is none. */
export function nextBill(c: any): { text: string; closes: string } | null {
	const n = M.billParts(c).nextBill;
	if (n < 0.005) return null;
	const cc = M.cycleClose(c);
	// A bill closed that no fetch has read: this spend is partly in it, and its closing day is behind.
	const on = unreadText(c) ? '' : c?.p2?.cycleTo || (cc.known ? cc.closesOn : '');
	return { text: money(n), closes: on ? 'closes ' + noYear(on) : '' };
}
/** A day within 60 days needs no year. */
export const noYear = (iso: string) => (Math.abs(M.daysUntil(iso)) < 60 ? M.formatDate(iso).replace(/^(\d\d-[A-Z][a-z]{2})-\d\d$/, '$1') : M.formatDate(iso));

/** The short facts under a card's name. The next bill has a line of its own, so its day is not said twice;
 *  the rest of a part-paid bill is the big figure, and the minimum is in the details. */
export function payLine(c: any, v: { line2: string }): string[] {
	const parts = tidy(v.line2).replace(/(\d\d-[A-Z][a-z]{2})-\d\d(?= \((\d+)d\))/, (m, d, n) => (Number(n) < 60 ? d : m)).split(' · ').filter(Boolean);
	const p = M.billParts(c);
	const owing = p.payNow > 0 && !p.awaiting;
	const out = parts.filter((x) => !/^min /.test(x) && !/ left$/.test(x) && !(nextBill(c) && x.startsWith('next bill ')) && !(owing && x.startsWith('closes ')));
	if (owing && !c.dueDate && !v.line2.startsWith('marked paid')) out.push('due day not known');
	return out;
}

/** The one line under a card's name: how the bill stands and its day. "Not paid" is the red figure
 *  itself; what was paid of a part-paid bill is in the details. */
export function rowLine(c: any, v: { pill: string; line2: string }): string {
	if (v.pill === 'IN CREDIT') return 'In credit';
	const word = v.pill === 'NOT PAID' ? '' : v.pill.charAt(0) + v.pill.slice(1).toLowerCase();
	const facts = payLine(c, v).filter((x) => !/ of ₹.* paid$/.test(x));
	const line = [word, ...facts].filter(Boolean).join(' · ');
	return line.charAt(0).toUpperCase() + line.slice(1);
}

/** The bank still asks for money on this card, so "Mark as paid" makes
 *  sense. A bill marked paid by hand can always be unmarked. */
export function canMarkPaid(c: any, override: any): boolean {
	if (override?.markedPaid) return true;
	const p = M.billParts(c);
	return p.payNow > 0 && !p.awaiting && !p.inCredit;
}
