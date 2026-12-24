import { describe, expect, it } from 'vitest';
import { day, dayLong, isoDay, time } from './format';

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
