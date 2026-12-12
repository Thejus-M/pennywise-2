import { describe, expect, it } from 'vitest';
import { billDetails, billView, canMarkPaid, fmtDate, fmtMoney, tidy } from './bills';

describe('bank text formatting', () => {
	it('money', () => {
		expect(fmtMoney('₹ 12223.04')).toBe('₹12,223.04');
		expect(fmtMoney('- ₹3,779.00')).toBe('-₹3,779');
		expect(fmtMoney('')).toBe('');
	});
	it('dates', () => {
		expect(fmtDate('30th Oct 2026')).toMatch(/^30-Oct/);
		expect(fmtDate('due soon')).toBe('due soon');
	});
	it('lines', () => {
		expect(tidy('paid ₹ 588.82 · 06 Nov 2026')).toMatch(/^paid ₹588\.82 · 06-Nov/);
	});
});

describe('part-paid and overdue bills', () => {
	// A card with a ₹10,000 bill, ₹4,000 paid since it, nothing new spent.
	const card = (extra = {}) => ({
		last4: '0220', bank: 'HDFC', total_outstanding: '₹ 6000.00', last_statement_amount: '₹ 10000.00',
		unbilled_purchases: '₹ 0.00', unsettled_amount: '', unbilled_credits: '', dueDate: '2026-12-02', paidSinceBill: 4000, ...extra
	});
	it('says how much of the bill is paid and what is left', () => {
		const v = billView(card(), false, '2026-11-21');
		expect(v.pill).toBe('PART PAID');
		expect(v.line2).toMatch(/^₹4,000 of ₹10,000 paid · ₹6,000 left/);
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
		expect(billDetails(paid, []).some((r) => r.k === 'Pay by')).toBe(false);
		expect(canMarkPaid(paid, undefined)).toBe(false);
	});
	it('a bill still owed keeps both, and a hand mark can be undone', () => {
		expect(billDetails(owing, []).some((r) => r.k === 'Pay by')).toBe(true);
		expect(canMarkPaid(owing, undefined)).toBe(true);
		expect(canMarkPaid(paid, { markedPaid: true })).toBe(true);
	});
});
