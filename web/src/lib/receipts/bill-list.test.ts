import { describe, expect, it } from 'vitest';
import { billCategory, dateNote, inFilter, itemDiscount, linkCandidates, matches, notFetchedSince, savedOn, stateMark, taxTotal } from './bill-list.ts';

const bill = (x: object = {}) => ({ id: 'b', state: 'unmatched', readState: 'read', merchant: 'Demo Mart', date: '2026-12-09', total: 100, items: [{ line: 1, description: 'Filter Coffee', amount: 100 }], ...x });

describe('the state of a bill', () => {
	it('says what is left to do', () => {
		expect(stateMark(bill()).key).toBe('link');
		expect(stateMark(bill({ total: 150 })).key).toBe('check');
		expect(stateMark(bill({ total: null })).key).toBe('check');
		expect(stateMark(bill({ items: [] })).key).toBe('link');
		expect(stateMark(bill({ suggestedTxn: 't' })).key).toBe('confirm');
		expect(stateMark(bill({ readState: 'failed' })).key).toBe('failed');
		expect(stateMark(bill({ scanning: true })).key).toBe('reading');
		expect(stateMark(bill({ state: 'linked', total: 150 })).key).toBe('linked');
	});
});
describe('filters and search', () => {
	const txn = { id: 't', category: '', split: { owed: 40, people: [{ person: 'Asha' }] } };
	it('finds by shop, item, person and amount, every word', () => {
		const row = { r: bill(), txn };
		for (const q of ['demo', 'coffee', 'asha', '100', 'mart coffee', '₹100', '']) expect(matches(row, q)).toBe(true);
		expect(matches(row, 'mart tea')).toBe(false);
		expect(matches({ r: bill({ total: 1200 }), txn: null }, '1,200')).toBe(true);
	});
	it('owed, no category, to link', () => {
		expect(inFilter({ r: bill({ state: 'linked' }), txn }, 'owed')).toBe(true);
		expect(inFilter({ r: bill(), txn: null }, 'owed')).toBe(false);
		expect(inFilter({ r: bill(), txn: null }, 'nocat')).toBe(true);
		expect(inFilter({ r: bill({ category: { category: 'Food' } }), txn: null }, 'nocat')).toBe(false);
		expect(inFilter({ r: bill(), txn: null }, 'link')).toBe(true);
	});
	it('the payment names the category, then you, then the reader', () => {
		const r = bill({ plan: { category: 'Mine' }, category: { category: 'Read' } });
		expect(billCategory(r, { category: 'Paid' }).by).toBe('payment');
		expect(billCategory(r).by).toBe('you');
		expect(billCategory(bill({ category: { category: 'Read' } })).by).toBe('suggested');
	});
});
describe('what a bill saved and taxed', () => {
	it('works out struck prices, free items and GST', () => {
		expect(itemDiscount({ amount: 80, original: 100 })).toEqual({ original: 100, saved: 20, free: false });
		expect(itemDiscount({ amount: 0, original: 30 })?.free).toBe(true);
		expect(itemDiscount({ amount: 80, original: 80 })).toBeNull();
		expect(savedOn({ items: [{ amount: 80, original: 100 }], discount: 5, fees: [{ waived: true, original: 25 }] })).toBe(50);
		expect(taxTotal({ taxes: [{ cgst: 2, sgst: 2 }] })).toBe(4);
		expect(taxTotal({ taxTotal: 7 })).toBe(7);
	});
});
describe('linking', () => {
	const t = (id: string, date: string, amount: number, x: object = {}) => ({ id, date, amount, ...x });
	it('same day first by amount, then 3 days, taken ones last', () => {
		const c = linkCandidates(bill(), [t('a', '2026-12-09', -90), t('b', '2026-12-09', -100), t('c', '2026-12-11', -100), t('d', '2026-12-20', -100), t('e', '2026-12-09', 100), t('f', '2026-12-09', -100, { transferId: 'x' })], new Set(['b']));
		expect(c.same.map((x) => x.t.id)).toEqual(['a', 'b']);
		expect(c.near.map((x) => x.t.id)).toEqual(['c']);
	});
	it('says how far away a payment is', () => {
		expect(dateNote('2026-12-09', '2026-12-09')).toBe('');
		expect(dateNote('2026-12-09', '2026-12-08')).toBe('1 day before the bill');
		expect(dateNote('2026-12-31', '2027-01-02')).toBe('2 days after the bill');
	});
	it('names the banks not fetched since the bill', () => {
		expect(notFetchedSince('2026-12-09', { SBI: '2026-12-08T10:00:00Z', HDFC: '2026-12-09T01:00:00Z' })).toEqual(['SBI']);
	});
});
