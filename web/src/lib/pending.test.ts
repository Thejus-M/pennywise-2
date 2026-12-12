import { describe, expect, it } from 'vitest';
import { withPending } from './pending';

const rows = [
	{ id: 'a', date: '2026-11-25', sectionFirst: true, sectionTotal: -10 },
	{ id: 'b', date: '2026-11-25', sectionFirst: false },
	{ id: 'c', date: '2026-11-20', sectionFirst: true, sectionTotal: -5 }
];
describe('bank pending rows', () => {
	it('go after the real rows of their day, or start their own day; totals stay', () => {
		const got = withPending(rows, [{ id: 'p1', date: '2026-11-25' }, { id: 'p2', date: '2026-11-23' }], (d) => 'L' + d);
		expect(got.map((r) => [r.id, r.sectionFirst, r.sectionLabel ?? '', r.sectionTotal ?? null])).toEqual([
			['a', true, '', -10],
			['b', false, '', null],
			['p1', false, '', null],
			['p2', true, 'L2026-11-23', 0],
			['c', true, '', -5]
		]);
		expect(withPending(rows, [], String)).toBe(rows);
	});
});
