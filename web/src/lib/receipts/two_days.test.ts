import { expect, test } from 'vitest';
import { madeAt } from '#lib/p2/bridge.ts';
import { twoDays } from '#lib/p2/snapshot.ts';
import { asksDate, inFilter } from './bill-list.ts';

test('two days are asked about once, and never for a ticket', () => {
	const d = { kind: 'bill', printed_on: '2026-12-01', taken: '2026-12-03 10:00:00' };
	expect(twoDays(d)).toEqual({ printed: '2026-12-01', photo: '2026-12-03', from: '' });
	expect(twoDays({ ...d, taken: '2026-12-01 23:00:00' })).toBeNull();
	expect(twoDays({ ...d, kind: 'movie' })).toBeNull();
	expect(twoDays({ ...d, taken: null })).toBeNull();
	expect(asksDate({ days: twoDays(d) })).toBe(true);
	const done = { days: twoDays({ ...d, date_from: 'photo' }) };
	expect(asksDate(done)).toBe(false);
	expect(inFilter({ r: { days: twoDays(d) }, txn: null }, 'date')).toBe(true);
	// A date that was typed is an answer too.
	expect(asksDate({ days: twoDays({ ...d, edited: ['date'] }) })).toBe(false);
});

test('the day of a screenshot comes from its name, else from the file', () => {
	const now = new Date(2026, 11, 26, 12).getTime();
	const f = (name: string, lastModified = now) => madeAt({ name, lastModified }, now);
	expect(f('Screenshot_20261101-221503.png')).toBe('2026-11-01 22:15:03');
	expect(f('Screenshot 2026-11-01 at 22.15.03.png')).toBe('2026-11-01 22:15:03');
	expect(f('IMG-20261101-WA0007.jpg')).toBe('2026-11-01 00:00:00');
	expect(f('20269901.jpg')).toBe('');
	expect(f('image.jpg')).toBe('');
	expect(f('image.jpg', new Date(2026, 10, 2, 9, 5, 6).getTime())).toBe('2026-11-02 09:05:06');
	expect(f('Screenshot_20271101-221503.png')).toBe('');
});
