import { describe, expect, it } from 'vitest';
import { categoryCounts, NO_CATEGORY, UNCATEGORIZED } from './categories';

// The category list pins "No category" and "Other categories" first, with 0 when no row is in them.
describe('category list data', () => {
	it('counts the two nothing-chosen groups apart', () => {
		const rows = [{ category: '' }, { category: 'Uncategorized' }, { category: 'Uncategorized' }, { category: 'Food', subcategory: 'Lunch' }];
		const c = categoryCounts(rows);
		expect(c.find((x) => x.name === NO_CATEGORY)?.n).toBe(1);
		expect(c.find((x) => x.name === UNCATEGORIZED)?.n).toBe(2);
		expect(c.find((x) => x.name === 'Food')?.subs).toEqual([['Lunch', 1]]);
	});
	it('a group with no row is absent from the counts (the list adds it with 0)', () => {
		expect(categoryCounts([{ category: 'Food' }]).map((x) => x.name)).toEqual(['Food']);
	});
});
