import { describe, expect, it } from 'vitest';
import { billCategory, countedCategory, dateNote, inFilter, itemDiscount, linkCandidates, searchCandidates, joinCandidates, matches, notFetchedSince, savedOn, stateMark, taxTotal } from './bill-list.ts';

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
describe('joining photos of one order', () => {
	it('offers the nearest day first, and no bill of another payment', () => {
		const all = [bill(), bill({ id: 'far', date: '2026-11-01' }), bill({ id: 'near', date: '2026-12-10' }), bill({ id: 'other', transactionId: 't2' }), bill({ id: 'no', state: 'ignored' }), bill({ id: 'reading', scanning: true })];
		expect(joinCandidates(bill({ transactionId: 't1' }), all).map((r) => r.id)).toEqual(['near', 'far']);
		expect(joinCandidates(bill(), all).map((r) => r.id)).toEqual(['other', 'near', 'far']);
	});
	it('shows the orders on their way under Arriving', () => {
		const d = (state: string) => ({ state }) as any;
		expect(inFilter({ r: bill(), txn: null, d: d('waiting') }, 'arriving')).toBe(true);
		expect(inFilter({ r: bill(), txn: null, d: d('received') }, 'arriving')).toBe(false);
		expect(inFilter({ r: bill(), txn: null }, 'arriving')).toBe(false);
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
		// Savings the prices already hold are counted once.
		expect(savedOn({ items: [{ amount: 80, original: 100 }], discount: 20, total: 80 })).toBe(20);
		expect(savedOn({ items: [{ amount: 80, original: 100 }], discount: 5, fees: [{ waived: true, original: 25 }] })).toBe(50);
		expect(taxTotal({ taxes: [{ cgst: 2, sgst: 2 }] })).toBe(4);
		expect(taxTotal({ taxTotal: 7 })).toBe(7);
	});
});
describe('linking', () => {
	const t = (id: string, date: string, amount: number, x: object = {}) => ({ id, date, amount, ...x });
	const ids = (l: { t: { id: string } }[]) => l.map((x) => x.t.id);
	it('the same amount first, then nearly the same, then the days around the bill', () => {
		const c = linkCandidates(bill(), [t('a', '2026-12-09', -90), t('b', '2026-12-09', -100), t('c', '2026-12-11', -100), t('d', '2026-12-20', -100), t('e', '2026-12-09', 100), t('f', '2026-12-09', -100, { transferId: 'x' }), t('g', '2026-12-10', -900), t('h', '2026-12-09', -400), t('i', '2026-12-19', -7)], new Set(['b']), '2026-12-26');
		expect([ids(c.exact), ids(c.alike), ids(c.near), c.more]).toEqual([['c', 'd', 'b'], ['a'], ['h', 'g'], 1]);
		// No date on the bill: the same amount still shows, the newest first.
		expect(ids(linkCandidates(bill({ date: '' }), [t('a', '2026-11-09', -100), t('b', '2026-12-09', -100), t('c', '2026-12-09', -7)], new Set(), '2026-12-26').exact)).toEqual(['b', 'a']);
		// The day of the photo counts too.
		expect(ids(linkCandidates(bill({ days: { printed: '2026-12-09', photo: '2026-12-20', from: '', file: false } }), [t('a', '2026-12-20', -7)], new Set(), '2026-12-26').near)).toEqual(['a']);
	});
	it('never drops a payment: what is not among the 8 alike is under its day', () => {
		const more = Array.from({ length: 8 }, (_, i) => t('o' + i, '2026-12-15', -101 - i));
		const c = linkCandidates(bill(), [t('sameday', '2026-12-09', -114.5), ...more], new Set(), '2026-12-26');
		expect([...c.exact, ...c.alike, ...c.near, ...c.far].map((x) => x.t.id)).toContain('sameday');
		// A small bill: 34 is not nearly 14.
		expect(ids(linkCandidates(bill({ total: 14 }), [t('a', '2026-12-09', -34)], new Set(), '2026-12-26').alike)).toEqual([]);
	});
	it('counts from the date that was chosen, not from the day of the photo', () => {
		const old = bill({ date: '2026-03-12', days: { printed: '2026-03-12', photo: '2026-12-26', from: 'printed', file: false } });
		const all = [t('dec', '2026-12-26', -100), t('dec7', '2026-12-26', -7), t('mar', '2026-03-13', -100), t('mar640', '2026-03-13', -640)];
		const c = linkCandidates(old, all, new Set(), '2026-12-26');
		expect([ids(c.exact), ids(c.near), ids(c.far)]).toEqual([['mar'], ['mar640'], ['dec']]);
	});
	it('an old bill gets the payments of its own time, not the newest ones', () => {
		const all = [t('today', '2026-12-26', -7), t('now', '2026-12-20', -104), t('same', '2026-12-25', -100), t('then', '2026-03-10', -100), t('close', '2026-03-20', -108), t('day', '2026-03-12', -640), t('week', '2026-03-22', -30)];
		const c = linkCandidates(bill({ date: '2026-03-12' }), all, new Set(), '2026-12-26');
		expect([ids(c.exact), ids(c.alike), ids(c.near), c.more, ids(c.far)]).toEqual([['then'], ['close'], ['day'], 1, ['same']]);
		expect(ids(linkCandidates(bill({ date: '2026-03-12' }), all, new Set(), '2026-12-26', 15).near)).toEqual(['day', 'week']);
		// A search looks everywhere, the nearest to the bill on top.
		expect(ids(searchCandidates(bill({ date: '2026-03-12' }), all, new Set(), '2026-12-26')).slice(0, 2)).toEqual(['day', 'then']);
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

it('an item of a split payment shows the category that is saved, not an old pick', () => {
	const c = (category: string, subcategory = '') => ({ category, subcategory });
	const two = { ...c('Food', 'Dinner'), categoryParts: [c('Food', 'Others'), c('Food', 'Dinner')] };
	// The second item was picked; the first counts in what is left.
	const r = { assign: { 2: c('Food', 'Others') } };
	expect([1, 2].map((l) => countedCategory(r, two, l).subcategory)).toEqual(['Dinner', 'Others']);
	// The payment got one category later: the old pick is history.
	expect(countedCategory(r, c('Fun'), 2)).toEqual({ category: 'Fun', subcategory: '', own: false });
});
