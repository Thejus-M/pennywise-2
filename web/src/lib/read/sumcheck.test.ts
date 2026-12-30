import { expect, test } from 'vitest';
import { sumCheck } from './items.ts';

const L = (amount: number, qty: number | null = null, rate: number | null = null, line = 1) => ({ line, description: 'X' + line, amount, qty, rate });

test('items, tax on top and a rounding add up to the total', () => {
	const c = sumCheck([L(200, 2, 100), L(100, null, null, 2)], 315.4, 300, 15);
	expect(c).toMatchObject({ ok: true, items: 300, subOff: 0, tax: 15, taxIn: false, other: 0.4 });
});
test('tax already in the prices is only shown', () => {
	const c = sumCheck([L(500)], 500, null, 23.81);
	expect(c).toMatchObject({ ok: true, taxIn: true, tax: 0, other: 0 });
});
test('a line whose count times rate is wrong, and a missing item, are found', () => {
	const c = sumCheck([L(250, 2, 100), L(80, null, null, 2)], 430, 430, 0);
	expect(c.bad).toEqual([{ line: 1, description: 'X1', want: 200, got: 250 }]);
	expect(c.subOff).toBe(100);
	expect(c.ok).toBe(false);
});
