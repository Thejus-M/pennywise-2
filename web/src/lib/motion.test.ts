import { describe, expect, it } from 'vitest';
import { firstTime, lerpArrays, pageDirection, springOut, staggerDelay } from './motion';

describe('motion helpers', () => {
	it('spring starts at 0, ends at 1 and overshoots a little', () => {
		expect(springOut(0)).toBeCloseTo(0);
		expect(springOut(1)).toBeCloseTo(1);
		const peak = Math.max(...Array.from({ length: 101 }, (_, i) => springOut(i / 100)));
		expect(peak).toBeGreaterThan(1);
		expect(peak).toBeLessThan(1.08);
	});
	it('stagger is capped', () => {
		expect(staggerDelay(0)).toBe(0);
		expect(staggerDelay(3)).toBe(84);
		expect(staggerDelay(50)).toBe(224);
	});
	it('arrays morph and stretch to the new length', () => {
		expect(lerpArrays([0, 10], [10, 20, 30], 0.5)).toEqual([5, 15, 20]);
		expect(lerpArrays([], [4], 1)).toEqual([4]);
	});
	it('page direction follows the tab order', () => {
		expect(pageDirection('/', '/transactions')).toBe('forward');
		expect(pageDirection('/bills', '/insights')).toBe('back');
		expect(pageDirection('/transactions', '/transactions')).toBe('none');
		expect(pageDirection('/x', '/')).toBe('none');
	});
	it('first time only once', () => {
		expect(firstTime('k')).toBe(true);
		expect(firstTime('k')).toBe(false);
	});
});
