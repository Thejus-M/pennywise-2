// Spot checks that the copied widget maths behaves as in the widget
// (cases from the widget's tests/test_model_js.py and test_dates_js.py).
import { describe, expect, it } from 'vitest';
import { sameRef } from '../p2/snapshot.ts';
import * as M from './widget.js';

describe('money', () => {
	it('uses Indian grouping and always shows the paise', () => {
		expect(M.formatGrouped(1234567.5)).toBe('12,34,567.50');
		expect(M.formatGrouped(100000)).toBe('1,00,000.00');
	});
	it('never shows -₹0 for float residue', () => {
		expect(M.formatAmount({ amount: 0.3 - 0.1 - 0.2, currency: 'INR' })).toBe('₹0.00');
		expect(M.formatAmount({ amount: -975.02, currency: 'INR' })).toBe('-₹975.02');
	});
	it('reads lakh and crore in amount input', () => {
		expect(M.parseAmountInput('1.5l')).toBe(150000);
		expect(M.parseAmountInput('2k')).toBe(2000);
	});
});

describe('dates', () => {
	it('labels day groups with the weekday', () => {
		expect(M.dateGroupLabel('2026-11-20', '2026-11-20')).toBe('Today · Friday, 20-Nov');
		expect(M.dateGroupLabel('2026-11-19', '2026-11-20')).toBe('Yesterday · Thursday, 19-Nov');
	});
	it('does not throw on a missing date', () => {
		expect(M.dateGroupLabel('', '2026-11-20')).toBe('No date');
	});
});

describe('transfers', () => {
	it('folds both legs into one card that adds nothing to the day total', () => {
		const a = { id: 'a', date: '2026-11-07', amount: -100, currency: 'INR', transferId: 'a>b' };
		const b = { id: 'b', date: '2026-11-07', amount: 100, currency: 'INR', transferId: 'a>b' };
		const groups = M.groupByDate(M.collapseTransfers([a, b], [{ id: 'a>b', matchedBy: 'ref' }], [a, b]), '2026-11-20');
		expect(groups).toHaveLength(1);
		expect(groups[0].rows).toHaveLength(1);
		expect(groups[0].total).toBe(0);
	});
	it('says "same reference" only when both bank texts carry it', () => {
		expect(sameRef('UPI/CR/111122223333/ASHA', 'UPI-ASHA-111122223333-UPI')).toBe(true);
		expect(sameRef('UPI/CR/444455556666/ASHA', 'IMPS P2A OUT')).toBe(false);
		expect(M.transferKind({ isTransfer: true, matchedBy: 'card' })).toBe('card');
		expect(M.transferKind({ isTransfer: true, matchedBy: 'ref' })).toBe('ref');
	});
});
