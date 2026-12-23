import { describe, expect, it } from 'vitest';
import * as M from './model/widget.js';
import { filterToQuery, queryToFilter, sameQuery } from './urlFilter';

describe('filters in the URL', () => {
	it('round-trips every part', () => {
		const f = { ...M.defaultFilter(), q: 'swiggy', dir: 'out', tracked: 'untracked', accounts: ['b', 'a'], min: 100, from: '2026-04-01', to: '2027-03-31' };
		const q = filterToQuery(f, 'Food Out');
		expect(q).toBe('q=swiggy&dir=out&tracked=untracked&acct=a%2Cb&min=100&from=2026-04-01&to=2027-03-31&cat=Food+Out');
		const back = queryToFilter(new URLSearchParams(q), M.defaultFilter(), ['a', 'b'])!;
		expect(back.category).toBe('Food Out');
		expect(back.filter).toEqual({ ...f, accounts: ['a', 'b'] });
	});
	it('the default filter is an empty query, and an empty query is no filter', () => {
		expect(filterToQuery(M.defaultFilter())).toBe('');
		expect(queryToFilter(new URLSearchParams(''), M.defaultFilter(), [])).toBeNull();
	});
	it('drops unknown values and accounts', () => {
		const back = queryToFilter(new URLSearchParams('dir=sideways&acct=zzz&month=2026-13&min=-5'), M.defaultFilter(), ['a'])!;
		expect(back.filter).toEqual(M.defaultFilter());
	});
	it('compares queries without caring for order or the "?"', () => {
		expect(sameQuery('dir=out&q=a', '?q=a&dir=out')).toBe(true);
		expect(sameQuery('', '')).toBe(true);
		expect(sameQuery('', '?')).toBe(true);
		expect(sameQuery('q=a+b', '?q=a%20b')).toBe(true);
		expect(sameQuery('dir=out', '?dir=in')).toBe(false);
		expect(sameQuery('dir=out', '')).toBe(false);
	});
	it('a query read back writes the same query (no rewrite loop)', () => {
		const back = queryToFilter(new URLSearchParams('dir=out&q=a&tracked=untracked'), M.defaultFilter(), [])!;
		expect(sameQuery(filterToQuery(back.filter, back.category), '?dir=out&q=a&tracked=untracked')).toBe(true);
	});
	it('keeps the accounts when none are known yet (cold load)', () => {
		expect(queryToFilter(new URLSearchParams('acct=HDFC%7Csavings%7C1234'), M.defaultFilter(), [])!.filter.accounts).toEqual(['HDFC|savings|1234']);
	});
});

describe('subcategory in the URL', () => {
	it('goes in only with its category, and comes back', () => {
		const q = filterToQuery(M.defaultFilter(), 'Entertainment', 'Movies');
		expect(q).toBe('cat=Entertainment&sub=Movies');
		const back = queryToFilter(new URLSearchParams(q), M.defaultFilter(), [])!;
		expect([back.category, back.subcategory]).toEqual(['Entertainment', 'Movies']);
		expect(filterToQuery(M.defaultFilter(), '', 'Movies')).toBe('');
		expect(queryToFilter(new URLSearchParams('sub=Movies&q=a'), M.defaultFilter(), [])!.subcategory).toBe('');
	});
	it('several categories go in and come back', () => {
		const picks = [{ c: 'Food', s: 'Lunch' }, { c: 'Travel', s: '' }];
		const q = filterToQuery(M.defaultFilter(), picks);
		expect(queryToFilter(new URLSearchParams(q), M.defaultFilter(), [])!.picks).toEqual(picks);
	});
});
