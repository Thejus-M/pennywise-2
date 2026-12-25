import { expect, test } from 'vitest';
import { madeAt } from '#lib/p2/bridge.ts';
import { twoDays } from '#lib/p2/snapshot.ts';
import { asksDate, inFilter } from './bill-list.ts';

test('two days are asked about once, and never for a ticket', () => {
	const d = { kind: 'bill', printed_on: '2026-12-01', taken: '2026-12-03 10:00:00' };
	expect(twoDays(d)).toEqual({ printed: '2026-12-01', photo: '2026-12-03', from: '', file: false });
	expect(twoDays({ ...d, taken_weak: true })?.file).toBe(true);
	expect(twoDays({ ...d, taken: '2026-12-01 23:00:00' })).toBeNull();
	expect(twoDays({ ...d, kind: 'movie' })).toBeNull();
	expect(twoDays({ ...d, taken: null })).toBeNull();
	expect(asksDate({ days: twoDays(d) })).toBe(true);
	const done = { days: twoDays({ ...d, date_from: 'photo' }) };
	expect(asksDate(done)).toBe(false);
	expect(inFilter({ r: { days: twoDays(d) }, txn: null }, 'date')).toBe(true);
	expect(twoDays({ ...d, taken: '2000-01-01 00:00:00' })).toBeNull();
	// A date that was typed is an answer too.
	expect(asksDate({ days: twoDays({ ...d, edited: ['date'] }) })).toBe(false);
});

test('the day of a screenshot comes from its name, else from the file', () => {
	const now = new Date(2026, 11, 26, 12).getTime();
	const f = (name: string, lastModified = now) => madeAt({ name, lastModified }, now).taken;
	expect(f('Screenshot_20261101-221503.png')).toBe('2026-11-01 22:15:03');
	expect(f('Screenshot 2026-11-01 at 22.15.03.png')).toBe('2026-11-01 22:15:03');
	expect(f('IMG-20261101-WA0007.jpg')).toBe('2026-11-01 00:00:00');
	expect(f('20269901.jpg')).toBe('');
	expect(f('image.jpg')).toBe('');
	expect(f('image.jpg', new Date(2026, 10, 2, 9, 5, 6).getTime())).toBe('2026-11-02 09:05:06');
	expect(f('Screenshot_20271101-221503.png')).toBe('');
	expect(f('Screenshot 2026-11-01 at 10.15.03 PM.png')).toBe('2026-11-01 22:15:03');
	expect(f('order_40320250117889.png')).toBe('');
	expect(f('1734120110512.jpg')).toBe('');
	// A Pixel names its photos by the time in Greenwich.
	const utc = new Date(Date.UTC(2026, 10, 1, 22, 15, 3));
	const two = (n: number) => String(n).padStart(2, '0');
	expect(f('PXL_20261101_221503123.jpg')).toBe(`2026-${two(utc.getMonth() + 1)}-${two(utc.getDate())} ${two(utc.getHours())}:${two(utc.getMinutes())}:03`);
	expect(f('WhatsApp Image 2026-11-01 at 9.15.03 PM.jpeg')).toBe('2026-11-01 21:15:03');
	const weak = (name: string) => madeAt({ name, lastModified: now - 9e8 }, now).weak;
	expect([weak('invoice.png'), weak('IMG-20261101-WA0007.jpg')]).toEqual([true, false]);
});
