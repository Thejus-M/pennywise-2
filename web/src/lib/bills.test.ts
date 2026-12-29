import { describe, expect, it } from 'vitest';
import { nextBill, payLine, rowLine, billDays, billDetails, billView, canMarkPaid, differenceText, paymentNotes, fmtDate, fmtMoney, tidy, unreadText } from './bills';
import { cardOverview, checksOf } from './p2/snapshot';
import * as M from './model/widget.js';

describe('bank text formatting', () => {
	it('money', () => {
		expect(fmtMoney('₹ 11847.06')).toBe('₹11,847.06');
		expect(fmtMoney('- ₹3,610.00')).toBe('-₹3,610.00');
		expect(fmtMoney('')).toBe('');
	});
	it('dates', () => {
		expect(fmtDate('30th Oct 2026')).toMatch(/^30-Oct/);
		expect(fmtDate('2026-12-15')).toMatch(/^15-Dec/);
		expect(tidy('paid ₹ 25.00 · 2026-12-15')).toMatch(/^paid ₹25\.00 · 15-Dec/);
		expect(fmtDate('due soon')).toBe('due soon');
	});
	it('lines', () => {
		expect(tidy('paid ₹ 412.35 · 06 Nov 2026')).toMatch(/^paid ₹412\.35 · 06-Nov/);
	});
});

describe('part-paid and overdue bills', () => {
	// A card with a ₹10,000 bill, ₹4,000 paid since it, nothing new spent.
	const card = (extra = {}) => ({
		last4: '9876', bank: 'HDFC', total_outstanding: '₹ 6000.00', last_statement_amount: '₹ 10000.00',
		unbilled_purchases: '₹ 0.00', unsettled_amount: '', unbilled_credits: '', dueDate: '2026-12-02', paidSinceBill: 4000, ...extra
	});
	it('says how much of the bill is paid and what is left', () => {
		const v = billView(card(), false, '2026-11-21');
		expect(v.pill).toBe('PART PAID');
		expect(v.line2).toMatch(/^₹4,000\.00 of ₹10,000\.00 paid · ₹6,000\.00 left/);
	});
	it('is overdue only after the due day, not on it', () => {
		expect(billView(card(), false, '2026-12-02').pill).toBe('PART PAID');
		expect(billView(card(), false, '2026-12-03').pill).toBe('OVERDUE');
	});
	it('leaves a bill with nothing paid, or marked paid, as the widget shows it', () => {
		expect(billView(card({ paidSinceBill: 0 }), false, '2026-11-21').partPaid).toBeNull();
		expect(billView(card(), true, '2026-11-21').partPaid).toBeNull();
	});
});

describe('a paid bill (R1-6)', () => {
	const paid = { last4: '1111', bank: 'HDFC', total_outstanding: '₹ 0.00', last_statement_amount: '₹ 5000.00', unbilled_purchases: '₹ 0.00', dueDate: '2026-11-21', payment_status: 'PAID' };
	const owing = { ...paid, total_outstanding: '₹ 5000.00', payment_status: '' };
	it('has no pay-by countdown and no Mark as paid', () => {
		expect(billDays(paid).find((r) => r.k === 'Pay by')?.v).not.toMatch(/left|due|overdue/);
		expect(canMarkPaid(paid, undefined)).toBe(false);
	});
	it('a bill still owed keeps both, and a hand mark can be undone', () => {
		expect(billDays(owing).find((r) => r.k === 'Pay by')?.v).toMatch(/left|due|overdue/);
		expect(canMarkPaid(owing, undefined)).toBe(true);
		expect(canMarkPaid(paid, { markedPaid: true })).toBe(true);
	});
});

describe('the card as the server sends it', () => {
	// Made up: a ₹1,200 bill, ₹200 of it paid, ₹400 spent since (₹100 of that not settled).
	const card = (extra: Record<string, unknown> = {}) => ({
		account_id: 'a1', name: 'HDFC card', last4: '9001', limit_minor: 1000000, statement_day: 12, statements: [],
		owed_minor: 140000, left_minor: 100000, cycle_minor: 40000,
		bill: { statement_id: 's1', from: '2026-11-13', closes_on: '2026-12-12', due_on: '2027-01-01', days_left: 9, amount_minor: 120000, min_due_minor: null, paid_minor: 20000, paid_marked: false },
		cycle_from: '2026-12-13', cycle_to: '2027-01-12', unread_bill_on: null,
		bank: { as_of: '2026-12-20', fetched_at: '2026-12-20T10:00:00Z', unsettled_minor: 10000, available_minor: 860000, status: 'PARTIALLY PAID', last_payment_minor: 20000, last_payment_on: '2026-12-15' },
		difference: null, ...extra
	});
	const view = (extra = {}) => cardOverview(card(extra), { id: 'a1', kind: 'credit_card' }, 'HDFC');
	const row = (c: unknown, k: string) => [...billDays(c), ...billDetails(c, [])].find((r) => r.k === k)?.v ?? '';

	it('keeps the server figures through the bill maths', () => {
		const p = M.billParts(view().overview);
		expect([p.payNow, p.nextBill, p.inCredit, p.awaiting]).toEqual([1000, 400, false, false]);
		expect(billView(view().overview, false, '2026-12-23').line2).toMatch(/^₹200\.00 of ₹1,200\.00 paid · ₹1,000\.00 left/);
	});
	it('a hand mark leaves the bill and this cycle alone', () => {
		const marked = view({ bill: { ...card().bill, paid_marked: true } });
		expect(marked.markedPaid).toBe(true);
		const p = M.billParts(marked.overview);
		expect([p.payNow, p.nextBill]).toEqual([1000, 400]);
		expect(billView(marked.overview, true).line2).toBe('marked paid · bank still asks ₹1,000.00');
	});
	it('shows the days of the bill and of this cycle, and leaves out what is not known', () => {
		const c = view().overview;
		expect(row(c, 'Last bill')).toMatch(/^13-Nov(-26)? to 12-Dec/);
		expect(row(c, 'Pay by')).toMatch(/^01-Jan/);
		expect(row(c, 'This cycle')).toMatch(/^13-Dec(-26)? to 12-Jan/);
		expect(row(c, 'Not settled yet')).toBe('₹100.00');
		expect(row(c, 'Limit available')).toBe('₹8,600.00');
		const bare = view({ bill: null, bank: null, cycle_from: null, cycle_to: null, statement_day: null, left_minor: 0, cycle_minor: 140000 }).overview;
		expect(billDays(bare)).toEqual([]);
		expect(billDetails(bare, []).map((r) => r.k)).toEqual(['New spend this cycle', 'Total owed now', 'Limit']);
		expect(billView(bare, false).pill).toBe('NO BILL YET');
	});
	it('a card that holds money', () => {
		const p = M.billParts(view({ owed_minor: -5000, left_minor: 0, cycle_minor: 0 }).overview);
		expect([p.inCredit, p.payNow]).toEqual([true, -50]);
	});
	it('says how far the payments are from the bank, and since when', () => {
		const d = { more_minor: 15000, since: '2026-12-08', can_be_unsettled: false };
		expect(differenceText(view({ difference: d }).overview)).toBe('HDFC says ₹150.00 more than the payments here.');
		expect(differenceText(view({ difference: { ...d, more_minor: -15000 } }).overview)).toBe('The payments here are ₹150.00 more than HDFC says.');
		expect(differenceText(view().overview)).toBe('');
		expect(paymentNotes(view().overview)).toEqual([]);
		const told = paymentNotes(view({ payment_in_doubt: '2026-12-27', credit_in_doubt: true }).overview);
		expect(told.map((t) => t[0])).toEqual([expect.stringMatching(/^This is HDFC's total/), 'This bill looks paid twice.']);
		expect(told[0][1]).toMatch(/^Your payment of 27-Dec.* may not be in it/);
		expect(unreadText(view({ unread_bill_on: '2027-01-12' }).overview)).toMatch(/^The bill of 12-Jan/);
	});
	it('the balance check names every account that differs', () => {
		const accounts = [
			{ id: 'a1', kind: 'credit_card', institution: 'HDFC', last4: '9001', gap_minor: 12345 },
			{ id: 's1', kind: 'savings', institution: 'SBI', last4: '1234', gap_minor: -5000, reading_on: '2026-12-20' },
			{ id: 's2', kind: 'savings', institution: 'SBI', last4: '5678', gap_minor: 40, reading_on: '2026-12-20' }
		];
		// The card's raw gap holds spends that are not settled: only its own difference counts.
		expect(Object.keys(checksOf(accounts, [card()]))).toEqual(['s1']);
		const both = checksOf(accounts, [card({ difference: { more_minor: 15000, since: '2026-12-08' } })]);
		expect(both.a1).toMatchObject({ problems: 1, gap: 150, bank: 'HDFC', key: 'HDFC|credit|9001', firstDate: '2026-12-08' });
		expect(both.s1).toMatchObject({ gap: -50, bank: 'SBI', key: 'SBI|checking|1234' });
	});
});

describe('the next bill', () => {
	const c = (o: object) => ({ bank: 'DEMO', last4: '1111', total_outstanding: '₹900.00', last_statement_amount: '₹600.00', unbilled_purchases: '₹300.00', unbilled_amount: '₹300.00', ...o });
	it('says what this cycle has so far, and nothing when there is none', () => {
		expect(nextBill(c({}))?.text).toBe('₹300.00');
		expect(nextBill(c({ total_outstanding: '₹600.00', unbilled_purchases: '₹0.00' }))).toBeNull();
	});
	it('a bill with no due day says so, and the day of the next bill is not said twice', () => {
		expect(payLine(c({}), { line2: 'closes 10-Jan-27' })).toEqual(['due day not known']);
		expect(payLine(c({ dueDate: '2026-12-31' }), { line2: 'due 31-Dec-26 (6d) · min ₹50' })).toEqual(['due 31-Dec (6d)']);
	});	it('every card has one line under its name', () => {
		const row = (o: object, today = '2026-12-20') => { const x = c(o); return rowLine(x, billView(x, false, today)); };
		expect(row({ dueDate: '2099-01-05' })).toMatch(/^Due 05-Jan/); // not paid: the red figure says it
		expect(rowLine(c({ dueDate: '2026-12-31' }), { pill: 'PART PAID', line2: '₹3.00 of ₹1,200.00 paid · ₹1,197.00 left · due 31-Dec-26 (6d)' })).toBe('Part paid · due 31-Dec (6d)');
		expect(rowLine(c({ total_outstanding: '- ₹40.00' }), { pill: 'IN CREDIT', line2: 'the card holds this for you' })).toBe('In credit');
	});
});
