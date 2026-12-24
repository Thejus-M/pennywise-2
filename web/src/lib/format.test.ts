import { describe, expect, it } from 'vitest';
import { globSync, readFileSync } from 'node:fs';
import { day, dayLong, dayWords, grouped, isoDay, moment, monthOf, rupees, time } from './format';

const now = new Date(2026, 11, 23, 12);
describe('days and times', () => {
	it('is always the local day', () => {
		const late = new Date(2026, 11, 23, 0, 30);
		expect(isoDay(late.toISOString())).toBe('2026-12-23');
		expect(time(late.toISOString())).toBe('00:30');
	});
	it('writes a day one way', () => {
		expect(day('2026-12-08', now)).toBe('08-Dec');
		expect(day('2025-12-18', now)).toBe('18-Dec-25');
		expect(day('soon', now)).toBe('soon');
	});
	it('names today and yesterday', () => {
		expect(dayLong('2026-12-23', now)).toBe('Today · Wednesday, 23-Dec');
		expect(dayLong('2026-12-22', now)).toBe('Yesterday · Tuesday, 22-Dec');
		expect(dayLong('2026-12-21', now)).toBe('Monday, 21-Dec');
	});
});

describe('money and words', () => {
	it('groups the Indian way, always with the paise', () => {
		expect([0, 5, 999.5, 1000, 123456.7, -98765432.1].map((n) => rupees(n))).toEqual(['₹0.00', '₹5.00', '₹999.50', '₹1,000.00', '₹1,23,456.70', '₹9,87,65,432.10']);
		expect(grouped(1234567, 0)).toBe('12,34,567');
		expect(grouped(0.1 + 0.2)).toBe('0.30');
	});
	it('writes months and moments', () => {
		expect(monthOf('2026-12')).toBe('December');
		expect(dayWords('2026-12-04', true)).toBe('4 Dec 2026');
		expect(moment(new Date(2026, 11, 18, 22, 41).toISOString(), now)).toBe('18-Dec 22:41');
		expect(moment('soon', now)).toBe('soon');
	});
	// The browser's own formats differ from phone to phone, and one page looked different from the next.
	it('no page writes a date or an amount in its own way', () => {
		const own = globSync('src/**/*.{svelte,ts}').filter((f) => !f.includes('.test.') && /\.toLocale(Date|Time)?String\(/.test(readFileSync(f, 'utf8')));
		expect(own).toEqual([]);
	});
});
