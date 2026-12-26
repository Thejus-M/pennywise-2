import { expect, test } from 'vitest';
import { howMuch, pillWidths } from './pills.ts';

test('a part twice as big is twice as wide, the smallest is a circle', () => {
	expect(pillWidths([236, 472], 24)).toEqual([24, 48]);
	expect(pillWidths([100, 100], 24)).toEqual([24, 24]);
	const w = pillWidths([1, 999], 24);
	expect(w[0]).toBe(24);
	expect(w[1]).toBeLessThanOrEqual(24 * 8);
});
test('says how many pieces, else the percent', () => {
	expect(howMuch(472, 708, 3)).toBe('2 of 3');
	expect(howMuch(354, 708, 3)).toBe('50%');
	expect(howMuch(708, 708, 3)).toBe('all 3');
	expect(howMuch(30, 100)).toBe('30%');
	expect(howMuch(100, 100)).toBe('all of it');
});
