import { describe, expect, it } from 'vitest';
import { globSync, readFileSync } from 'node:fs';
import { formatClock } from './model/widget.js';
import { day, dayField, dayLong, dayWords, grouped, isoDay, moment, monthOf, readDay, readTime, rupees, time } from './format';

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
		expect(dayWords('2026-12-04', true)).toBe('04-Dec-26');
		expect(moment(new Date(2026, 11, 18, 22, 41).toISOString(), now)).toBe('18-Dec 22:41');
		expect(moment('soon', now)).toBe('soon');
	});
	// The browser's own formats differ from phone to phone, and one page looked different from the next.
	it('no page writes a date or an amount in its own way', () => {
		const own = globSync('src/**/*.{svelte,ts}').filter((f) => !f.includes('.test.') && /\.toLocale(Date|Time)?String\(/.test(readFileSync(f, 'utf8')));
		expect(own).toEqual([]);
	});
});

describe('what a person types', () => {
	it('reads a day only as day, month, year', () => {
		const now = new Date(2026, 11, 29);
		for (const t of ['29-12-26', '29-12', '29-Dec', '29/12/2026', '29 dec 26']) expect(readDay(t, now), t).toBe('2026-12-29');
		for (const t of ['12-29-26', '31-11-26', 'soon', '']) expect(readDay(t, now), t).toBe('');
	});
	it('takes the nearest such day when no year is typed, or the next one', () => {
		const dec = new Date(2026, 11, 29), jan = new Date(2027, 0, 2);
		expect(readDay('02-Jan', dec)).toBe('2027-01-02');
		expect(readDay('2-1', dec)).toBe('2027-01-02');
		expect(readDay('29-Dec', jan)).toBe('2026-12-29');
		expect(readDay('29-Dec', jan, true)).toBe('2027-12-29');
		expect(readDay('28-Dec', dec, true)).toBe('2027-12-28');
		expect(readDay('02-01-26', dec)).toBe('2026-01-02');
		expect(readDay('29-Feb', new Date(2028, 0, 5))).toBe('2028-02-29');
		expect(dayField('2026-01-02')).toBe('02-Jan-26');
	});
	it('reads a time and writes it in 24 hours', () => {
		for (const t of ['20:15', '2015', '20.15', '8:15 pm', '8.15pm', '20:15:09']) expect(readTime(t), t).toBe('20:15');
		expect(readTime('12:05 am')).toBe('00:05');
		expect(readTime('9:05')).toBe('09:05');
		for (const t of ['24:00', '8:60', '13:00 pm', '8']) expect(readTime(t), t).toBe('');
		expect(formatClock('8:15')).toBe('08:15');
		expect(formatClock('20:15')).toBe('20:15');
	});
});

// A native date or time field writes in the order of the browser's language: only PickDay has one, out of sight.
it('no screen has a date or time field of the browser, or a clock with AM and PM', () => {
	const files = import.meta.glob('../**/*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
	expect(Object.keys(files).length).toBeGreaterThan(100);
	const bad = Object.entries(files).filter(([p, s]) => !p.endsWith('/PickDay.svelte') && /type="(date|time|datetime-local)"|toLocale(Date|Time)String|hour12/.test(s)).map(([p]) => p);
	expect(bad).toEqual([]);
});
