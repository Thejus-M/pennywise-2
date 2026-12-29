import { describe, expect, it } from 'vitest';
import { budgetBar, overlapOf, paymentsIn, quickRanges, rangeLabel, whenLabel } from './trips';

describe('trips helpers', () => {
	it('quick ranges', () => {
		// 2026-11-26 is a Thursday
		expect(quickRanges('2026-11-26')).toEqual([
			{ label: 'This weekend', start: '2026-11-28', end: '2026-11-29' },
			{ label: 'Next week', start: '2026-11-30', end: '2026-12-06' }
		]);
		expect(quickRanges('2026-11-29')[0]).toEqual({ label: 'This weekend', start: '2026-11-29', end: '2026-11-29' });
	});
	it('payments that would join, and overlaps', () => {
		const tx = [
			{ id: 'a', date: '2026-12-12', amount: -100 },
			{ id: 'b', date: '2026-12-13', amount: 50 },
			{ id: 'c', date: '2026-12-13', amount: -10, transferId: 'x' },
			{ id: 'd', date: '2026-12-14', amount: -10, tripId: 9 },
			{ id: 'e', date: '2026-12-20', amount: -10 }
		];
		expect(paymentsIn(tx, '2026-12-12', '2026-12-18').map((t) => t.id)).toEqual(['a']);
		expect(paymentsIn(tx, '2026-12-12', '2026-12-18', 9).map((t) => t.id)).toEqual(['a', 'd']);
		expect(overlapOf([{ id: 1, name: 'Kerala', start: '2026-12-02', end: '2026-12-05' }], '2026-12-04', '2026-12-08')?.name).toBe('Kerala');
	});
	it('wording', () => {
		expect(rangeLabel('2026-12-12', '2026-12-18', 2026)).toBe('12-Dec – 18-Dec');
		expect(rangeLabel('2026-11-28', '2026-12-03', 2026)).toBe('28-Nov – 03-Dec');
		expect(whenLabel({ status: 'now', dayOf: 3, days: 7 })).toBe('Day 3 of 7');
		expect(whenLabel({ status: 'planned', startsIn: 12, days: 7 })).toBe('In 12 days · 7 days');
		expect(budgetBar(950, 1000)).toEqual({ pct: 0.95, tone: 'near' });
		expect(budgetBar(1200, 1000).tone).toBe('over');
	});
});
