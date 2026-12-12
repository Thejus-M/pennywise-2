// Every detail line of one credit card, as label/value pairs (empty ones
// left out). Shared by the phone BILLS section and the Bills page.
import * as M from '#lib/model/widget.js';

/* eslint-disable @typescript-eslint/no-explicit-any */
const money = (n: number) => '₹' + M.formatGrouped(n);

const MONTHS: Record<string, string> = { jan: '01', feb: '02', mar: '03', apr: '04', may: '05', jun: '06', jul: '07', aug: '08', sep: '09', oct: '10', nov: '11', dec: '12' };

/** A bank's money text ("₹ 12223.04", "- ₹3,779.00") in our format; "" stays "". */
export function fmtMoney(text: string): string {
	if (!text || !/\d/.test(text)) return text || '';
	const v = M.parseCurrencyString(text);
	if (!Number.isFinite(v)) return text;
	return (v < 0 ? '-' : '') + money(Math.abs(v));
}

/** "30th Oct 2026", "06 Nov 2026" → "30-Oct" (our one date format); else unchanged. */
export function fmtDate(text: string): string {
	const m = /(\d{1,2})(?:st|nd|rd|th)?\s+([A-Za-z]{3})[a-z]*\.?,?\s+(\d{4})/.exec(text || '');
	if (!m || !MONTHS[m[2].toLowerCase()]) return text || '';
	return M.formatDate(`${m[3]}-${MONTHS[m[2].toLowerCase()]}-${m[1].padStart(2, '0')}`);
}

/** Cleans a line from the bill maths: raw "₹ 588.82" and "06 Nov 2026" in our formats. */
export function tidy(text: string): string {
	return String(text || '')
		.replace(/(?:-\s?)?₹\s?-?\s?[\d,]+(?:\.\d+)?/g, (x) => fmtMoney(x))
		.replace(/\d{1,2}(?:st|nd|rd|th)?\s+[A-Za-z]{3}[a-z]*\.?,?\s+\d{4}/g, (x) => fmtDate(x));
}

export function billDetails(c: any, pools: any[]): { k: string; v: string }[] {
	const parts = M.billParts(c);
	const cc = M.cycleClose(c);
	const pool = pools.find((p: any) => (p.members ?? []).some((m: any) => (m.last4 ?? m) === c.last4));
	const rows = [
		{ k: 'Last bill', v: parts.hasBreakdown ? fmtMoney(c.last_statement_amount) : '' },
		{
			k: 'Paid into card',
			v: parts.paidIn > 0 ? money(parts.paidIn) : M.parseCurrencyString(c.credited_this_cycle) !== 0 ? fmtMoney(c.credited_this_cycle) : ''
		},
		{
			k: 'Paid, bank not updated',
			v: parts.awaiting ? money(parts.awaitingAmount) + (parts.awaitingDate ? '  ·  ' + M.formatShortDate(parts.awaitingDate, true) : '') : ''
		},
		{ k: 'Left to pay', v: parts.payNow > 0 ? money(parts.payNow) : '' },
		{ k: 'In credit', v: parts.inCredit ? money(Math.abs(parts.payNow)) : '' },
		{ k: 'Last bill closed', v: cc.known ? M.formatShortDate(cc.lastClosed, true) : M.formatShortDate(c.statementDate, true) },
		{ k: 'Minimum due', v: parts.payNow > 0 ? fmtMoney(c.minimum_due || '') : '' },
		// A paid bill has no "due today" (QA R1-6).
		{ k: 'Pay by', v: c.dueDate && parts.payNow > 0 && !parts.awaiting ? M.formatShortDate(c.dueDate, true) + '  ·  ' + M.dueCountdown(c.dueDate) : '' },
		{ k: 'Next bill closes', v: cc.known ? M.formatShortDate(cc.closesOn, true) : '' },
		{ k: 'Bill so far', v: Math.round(parts.nextBill) > 0 ? money(parts.nextBill) : '' },
		{ k: 'Total outstanding', v: fmtMoney(c.total_outstanding) },
		{ k: 'Unsettled / loans', v: fmtMoney(c.unsettled_amount || '') },
		{
			k: 'Limit',
			v:
				fmtMoney(c.credit_limit_total || '') +
				(c.credit_limit_total && pool && pool.cards > 1
					? `  ·  shared with ${pool.cards - 1} other card${pool.cards > 2 ? 's' : ''}`
					: '')
		},
		{ k: 'Available', v: fmtMoney(c.available_limit || '') },
		{ k: 'Used', v: pool && pool.limit > 0 ? money(pool.used) : '' },
		{ k: 'Last payment', v: fmtMoney(c.last_payment_amount || '') + (c.last_payment_date ? '  ·  ' + fmtDate(c.last_payment_date) : '') },
		{ k: 'Status', v: String(c.payment_status || '').toLowerCase().replace(/^./, (x: string) => x.toUpperCase()) }
	];
	return rows.filter((r) => r.v);
}

/** The widget's bill row view, plus the part-paid state (BC2): money paid
 *  into the card since the bill that does not cover all of it yet. The
 *  row then says "₹X of ₹Y paid" and how much is left, and the pill reads
 *  PART PAID (OVERDUE stays once the due day has passed). */
export function billView(c: any, markedPaid: boolean, today = M.todayIso()) {
	const v = M.billRowView(c, markedPaid);
	const p = M.billParts(c);
	const paid = Number(c?.paidSinceBill) || 0;
	if (markedPaid || p.awaiting || p.inCredit || p.payNow <= 0 || paid <= 0) return { ...v, partPaid: null };
	const total = paid + p.payNow;
	const overdue = !!c.dueDate && c.dueDate < today;
	return {
		...v,
		pill: overdue ? 'OVERDUE' : 'PART PAID',
		pillTone: overdue ? 'debit' : 'pending',
		line2: `${money(Math.round(paid))} of ${money(Math.round(total))} paid · ${money(Math.round(p.payNow))} left` + (v.line2 ? ' · ' + v.line2 : ''),
		partPaid: { paid, total, left: p.payNow }
	};
}

/** The bank still asks for money on this card, so "Mark as paid" makes
 *  sense. A bill marked paid by hand can always be unmarked. */
export function canMarkPaid(c: any, override: any): boolean {
	if (override?.markedPaid) return true;
	const p = M.billParts(c);
	return p.payNow > 0 && !p.awaiting && !p.inCredit;
}
