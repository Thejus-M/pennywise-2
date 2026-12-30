import { describe, expect, it } from 'vitest';
import { kindList, kindsOfTxn, moreChips, moreFilter, removeMore, toggleKind } from './more-filters';
import { filterToQuery, queryToFilter } from './urlFilter';
import * as M from './model/widget.js';

const rows = [
	{ id: 'a', amount: -100, category: 'Transport', subcategory: 'Petrol' },
	{ id: 'b', category: 'Fun', subcategory: 'Movies', split: { people: ['Asha'] } },
	{ id: 'c', category: 'Food', subcategory: '', tripId: 't' },
	{ id: 'd', amount: -100, category: '', subcategory: '' }
];
const x = { receipts: { c: [{ kind: 'bill' }], d: [{ kind: 'petrol' }, { kind: 'upi' }] }, notes: { c: 'lunch', d: '  ' } };
const ids = (f: object) => moreFilter(rows, f, x).map((t) => t.id).join('');

describe('the filter for what a payment is', () => {
	it('takes the photo or the category, and several kinds at once', () => {
		expect(ids({})).toBe('abcd');
		expect(ids({ kinds: 'petrol' })).toBe('ad');
		expect(ids({ kinds: 'petrol,movie' })).toBe('abd');
		expect(ids({ kinds: 'none' })).toBe('ab');
		expect(ids({ kinds: 'nonsense' })).toBe('abcd');
		expect(kindsOfTxn(rows[3], x.receipts.d)).toEqual(['petrol', 'upi']);
	});
	it('split, note and trip', () => {
		expect([ids({ shared: 'yes' }), ids({ note: 'yes' }), ids({ note: 'no' }), ids({ trip: 'yes' }), ids({ trip: 'no', kinds: 'petrol' })]).toEqual(['b', 'c', 'abd', 'c', 'ad']);
	});
	it('a chip for each part, and a tap takes only that one off', () => {
		const f = { kinds: 'petrol,movie', trip: 'yes' };
		expect(moreChips(f).map((c) => c.label)).toEqual(['Petrol', 'Movie', 'In a trip']);
		expect(removeMore(f, 'more:kinds:petrol')).toEqual({ kinds: 'movie', trip: 'yes' });
		expect(moreChips(removeMore(f, 'more:trip'))).toHaveLength(2);
		expect(toggleKind('movie', 'movie')).toBe('any');
		expect(kindList(toggleKind('any', 'train'))).toEqual(['train']);
	});
	it('goes through the address of the page', () => {
		const f = { ...M.defaultFilter(), kinds: 'petrol,movie', note: 'yes' };
		const q = filterToQuery(f);
		expect(queryToFilter(new URLSearchParams(q), M.defaultFilter(), [])!.filter).toEqual(f);
		expect(queryToFilter(new URLSearchParams('kinds=boat&note=maybe'), M.defaultFilter(), [])!.filter).toEqual(M.defaultFilter());
	});
});

it('a credit card bill payment is its own kind', () => {
	expect(kindsOfTxn({ cardBill: true, category: '' }, [])).toContain('card');
	expect(kindsOfTxn({ category: 'Food' }, [])).not.toContain('card');
});
