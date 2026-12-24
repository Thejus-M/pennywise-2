import { describe, expect, it } from 'vitest';
import { byDay, jobName, took } from './ai.ts';

describe('times of the local model', () => {
	it('says a time in words', () => {
		expect([4.21, 9.96, 38.4, 59.7, 60, 385, 3600, 3840].map(took)).toEqual(['4.2 s', '10 s', '38 s', '1 min', '1 min', '6 min 25 s', '1 h', '1 h 4 min']);
	});
	it('groups by day and keeps a job it does not know', () => {
		const r = (at: string) => ({ at, job: 'read' }) as any;
		const d = byDay([r('2026-12-24T12:00:00Z'), r('2026-12-24T11:00:00Z'), r('2026-12-22T12:00:00Z')]);
		expect(d.map((x) => x.rows.map((y) => y.i))).toEqual([[0, 1], [2]]);
		expect(jobName('new')).toBe('new');
	});
});
