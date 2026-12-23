import { describe, expect, it } from 'vitest';
import { categoryCounts, filterByCategory, filterByPicks, inCategory, togglePick } from './categories';

const rows = [
	{ id: '1', category: 'Food', subcategory: 'Lunch' },
	{ id: '2', category: 'Food' },
	{ id: '3', category: '' },
	{ id: '4', category: 'Uncategorized', subcategory: 'Miscellaneous' },
	{ id: '5', transferId: '5>6' },
	{ id: '6', transferId: '5>6' },
	{ id: '7', transferSelf: true },
	{ id: '8' }
];
const ids = (r: { id: string }[]) => r.map((t) => t.id);

describe('category filter', () => {
	it('No category: rows with nothing set; Uncategorized: rows with the word; never transfers', () => {
		expect(ids(filterByCategory(rows, 'No category'))).toEqual(['3', '8']);
		expect(ids(filterByCategory(rows, 'Uncategorized'))).toEqual(['4']);
	});
	it('subcategory narrows, Uncategorized too', () => {
		expect(ids(filterByCategory(rows, 'Uncategorized', 'Miscellaneous'))).toEqual(['4']);
		expect(ids(filterByCategory(rows, 'No category', '(none)'))).toEqual(['3', '8']);
		expect(ids(filterByCategory(rows, 'Food', 'Lunch'))).toEqual(['1']);
		expect(ids(filterByCategory(rows, 'Food', '(none)'))).toEqual(['2']);
	});
	it('no category picked: every row', () => {
		expect(filterByCategory(rows, '')).toHaveLength(rows.length);
		expect(inCategory(rows[4], '')).toBe(true);
	});
	it('counts equal the rows the list shows, for every category and subcategory', () => {
		const counts = categoryCounts(rows);
		for (const c of counts) {
			expect(filterByCategory(rows, c.name)).toHaveLength(c.n);
			for (const [s, n] of c.subs) expect(filterByCategory(rows, c.name, s)).toHaveLength(n);
		}
		expect(counts.find((c) => c.name === 'No category')?.n).toBe(2);
		expect(counts.find((c) => c.name === 'Uncategorized')?.n).toBe(1);
		expect(counts.reduce((s, c) => s + c.n, 0)).toBe(5); // 3 transfer rows left out
	});
	it('the current pick stays in the list with 0', () => {
		expect(categoryCounts([], 'Food')).toEqual([{ name: 'Food', n: 0, subs: [] }]);
		expect(categoryCounts([rows[1]], 'Food', 'Lunch')).toEqual([{ name: 'Food', n: 1, subs: [['(none)', 1], ['Lunch', 0]] }]);
	});

	it('several picks add up; toggling removes; a sub swaps the whole category', () => {
		const a = togglePick([], 'Food');
		const b = togglePick(a, 'No category');
		expect(ids(filterByPicks(rows, b))).toEqual(['1', '2', '3', '8']);
		expect(togglePick(b, 'Food')).toEqual([{ c: 'No category', s: '' }]);
		expect(togglePick(a, 'Food', 'Lunch')).toEqual([{ c: 'Food', s: 'Lunch' }]);
		expect(togglePick([{ c: 'Food', s: 'Lunch' }, { c: 'Food', s: '(none)' }], 'Food')).toEqual([{ c: 'Food', s: '' }]);
		expect(filterByPicks(rows, [])).toHaveLength(rows.length);
	});
	it('every pick is listed in the counts, even with no rows', () => {
		const got = categoryCounts([], [{ c: 'Food', s: 'Lunch' }, { c: 'Travel', s: '' }]);
		expect(got.map((c) => c.name).sort()).toEqual(['Food', 'Travel']);
	});
});
