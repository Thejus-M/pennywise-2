import { expect, test } from 'vitest';
import { categoryCounts, inCategory } from './categories.ts';
const t = { category: 'Groceries', subcategory: 'Dairy', categoryParts: [{ category: 'Groceries', subcategory: 'Dairy', amount: 60 }, { category: 'Groceries', subcategory: 'Snacks', amount: 30 }, { category: 'Personal Care', subcategory: '', amount: 10 }] };
test('a payment in several categories is found in each, and counts once in each', () => {
	expect(inCategory(t, 'Personal Care')).toBe(true);
	expect(inCategory(t, 'Groceries', 'Snacks')).toBe(true);
	expect(inCategory(t, 'Travel')).toBe(false);
	expect(categoryCounts([t]).map((c) => [c.name, c.n])).toEqual([['Groceries', 1], ['Personal Care', 1]]);
});
