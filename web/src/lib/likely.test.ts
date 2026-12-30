import { expect, test } from 'vitest';
import { choiceText, findCategories, likely } from './likely.ts';
const cats = [
	{ name: 'Food Out', subcategories: ['Delivery', 'Restaurant'] },
	{ name: 'Groceries', subcategories: ['Provisions'] },
	{ name: 'Salary', subcategories: [] },
	{ name: 'Travel', subcategories: ['Food'] }
];
const pay = (id: string, o: any) => ({ id, amount: -10, date: '2026-12-01', groupKey: 'payee:A', category: '', subcategory: '', ...o });
test('the model, then the payee, then the most used; once each', () => {
	const t = pay('t', { ai: { category: 'Groceries', subcategory: 'Provisions' } });
	const all = [
		t,
		pay('1', { category: 'Food Out', subcategory: 'Delivery', date: '2026-11-01' }),
		pay('2', { category: 'Travel', subcategory: 'Food', date: '2026-10-01' }),
		pay('3', { category: 'Groceries', subcategory: 'Provisions', groupKey: 'payee:B' }),
		pay('4', { category: 'Groceries', subcategory: '', groupKey: 'payee:B' }),
		pay('5', { category: 'Groceries', subcategory: '', groupKey: 'payee:B' })
	];
	expect(likely(t, all, cats).map(choiceText)).toEqual(['Groceries › Provisions', 'Food Out › Delivery', 'Groceries', 'Travel › Food']);
	expect(likely(t, all, cats, 2)).toHaveLength(2);
});
test('money in does not get what money out gets, nor a transfer, nor a category that is gone', () => {
	const t = pay('t', { amount: 50, groupKey: 'payee:Z' });
	const all = [pay('1', { category: 'Food Out' }), pay('2', { amount: 5, category: 'Salary' }), pay('3', { amount: 5, category: 'Food Out', transferId: 'x' }), pay('4', { amount: 5, category: 'Old one' })];
	expect(likely(t, all, cats).map(choiceText)).toEqual(['Salary']);
});
test('the search finds groups and parts together', () => {
	expect(findCategories('deli', cats).map(choiceText)).toEqual(['Food Out › Delivery']);
	expect(findCategories('food', cats).map(choiceText).slice(0, 2)).toEqual(['Food Out', 'Travel › Food']);
	expect(findCategories('food rest', cats).map(choiceText)).toEqual(['Food Out › Restaurant']);
	expect(findCategories(' ', cats)).toEqual([]);
	expect(findCategories('xyz', cats)).toEqual([]);
});

test('findCategories skips a category or subcategory with no name, and never throws', () => {
	const cats = [{ name: 'Savings', subcategories: ['Deposit', null as unknown as string] }, { name: undefined as unknown as string }, null as unknown as { name: string }];
	expect(findCategories('sav', cats)[0]).toEqual({ category: 'Savings', sub: '' });
	expect(findCategories('dep', cats)).toEqual([{ category: 'Savings', sub: 'Deposit' }]);
});

test('findCategories gives one hit for a name that an income and a spend category share', () => {
	const cats = [{ name: 'Others', subcategories: ['Misc'] }, { name: 'Others', subcategories: ['Misc'] }];
	expect(findCategories('oth', cats)).toEqual([{ category: 'Others', sub: '' }, { category: 'Others', sub: 'Misc' }]);
});
