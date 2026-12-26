// Reading a bill on the device, on made-up bills.
import { expect, test } from 'vitest';
import { dateOf, guess, paymentOf, totals } from './guess.ts';
import { letters, lines, spots, turned, words, type Run } from './ocr.ts';
import { LETTERS } from './letters.ts';

const bill = ['CORNER STORE', 'GSTIN 29ABCDE1234F1Z5', 'Date: 14/11/2026 18:05', 'Bread 2 x 45.00 90.00', 'Milk 1 62.50', 'Sub Total 152.50', 'Round off 0.50', 'Grand Total ₹153.00', 'Total Qty: 3', 'Thank you'];

test('the total, the day and the shop of a printed bill', () => {
	expect(guess(bill, '2026-11-20')).toEqual({ total: 153, date: '2026-11-14', shop: 'CORNER STORE', payment: null });
	expect(totals(['Item total', '₹400.00', 'To pay', '₹431.00'])[0]).toBe(431);
	expect(totals(['Total GST 12.00', 'Total savings 40.00'])).toEqual([]);
});
test('the day: never after the photo, no expiry day, a date without a year', () => {
	expect(dateOf(['Best before 02 Jan 2026', 'Ordered on 3 Dec'], '2026-12-10')).toBe('2026-12-03');
	expect(dateOf(['Delivered 28 Dec'], '2026-01-02')).toBe('2025-12-28');
	expect(dateOf(['Date 31/02/2026', 'Date 25-12-2027'], '2026-12-10')).toBeNull();
});
test('the payment with the amount of the bill near its day, and none when two fit', () => {
	const pay = (id: string, date: string, amount: number, name = 'Other') => ({ id, date, amount, name });
	const all = [pay('far', '2026-08-14', -153), pay('ok', '2026-11-15', -153), pay('bread', '2026-11-14', -90), pay('in', '2026-11-14', 153)];
	expect(guess(bill, '2026-11-20', all).payment).toBe('ok');
	expect(paymentOf(bill, '2026-11-14', [153], [pay('a', '2026-11-14', -153), pay('b', '2026-11-14', -153)], true)).toBeNull();
	expect(guess(bill, '2026-11-20', [pay('bread', '2026-11-14', -90)]).payment, 'an item is no payment').toBeNull();
});

const w = 64, h = 32;
test('lines of print become boxes, and a letter that stays counts once', () => {
	const map = new Float32Array(w * h);
	for (let y = 10; y < 16; y++) for (let x = 8; x < 40; x++) map[y * w + x] = 0.9;
	const [box, ...more] = spots(map, w, h);
	expect(more).toEqual([]);
	expect(box.x0).toBeLessThan(8);
	expect(box.y1).toBeGreaterThan(16);
	const n = LETTERS.length, steps = [LETTERS.indexOf('7'), LETTERS.indexOf('7'), 0, LETTERS.indexOf('7'), LETTERS.indexOf('₹')];
	const out = new Float32Array(steps.length * n);
	steps.forEach((k, t) => (out[t * n + k] = 1));
	expect(letters(out, steps.length, n)).toEqual({ text: '77₹', sure: 1 });
	expect(n).toBe(438);
});
test('words of one row are one line, left to right', () => {
	const at = (text: string, x: number, y: number) => ({ text, x, y, w: 30, h: 10, sure: 1 });
	expect(lines([at('90.00', 100, 21), at('Total', 0, 40), at('Bread', 0, 20), at('152.50', 100, 38)])).toEqual(['Bread 90.00', 'Total 152.50']);
});
test('a photo on its side is read turned', async () => {
	const p = { data: new Uint8Array(4 * 6 * 4).map((_, i) => i), w: 6, h: 4 };
	expect(turned(turned(p), true).data).toEqual(p.data);
	const seen: number[][] = [];
	const find: Run = async (_, dims) => {
		const [, , mh, mw] = dims;
		seen.push([mw, mh]);
		const map = new Float32Array(mw * mh);
		for (let k = 0; k < 5; k++)
			for (let a = 10; a < 80; a++) for (let b = 0; b < 5; b++) {
				const [x, y] = mw > mh ? [8 + k * 16 + b, a] : [a, 8 + k * 16 + b]; // standing lines while it lies
				map[y * mw + x] = 0.9;
			}
		return { data: map, dims: [1, 1, mh, mw] };
	};
	const read: Run = async () => {
		const d = new Float32Array(LETTERS.length);
		d[LETTERS.indexOf('A')] = 1;
		return { data: d, dims: [1, 1, LETTERS.length] };
	};
	const got = await words({ data: new Uint8Array(160 * 96 * 4), w: 160, h: 96 }, find, read);
	expect(seen).toEqual([[160, 96], [96, 160], [96, 160]]);
	expect(got.length).toBe(5);
});

test('a rupee sign that was read as a digit is no part of the total', () => {
	const odd = bill.map((l) => l.replace('₹153.00', '2153.00'));
	expect(guess(odd, '2026-11-20').total).toBe(153);
	expect(guess(['Item total 2150.00', 'Grand Total 2153.00', 'Bread 153.00'], '2026-11-20').total, 'the big one is real').toBe(2153);
	expect(guess(['Total 2153.00'], '2026-11-20').total).toBe(2153);
	expect(guess(['Date 14/11/2026', 'Total 2153.00'], '2026-11-20', [{ id: 'p', date: '2026-11-14', amount: -153, name: 'X' }])).toMatchObject({ total: 153, payment: 'p' });
});

test('the sum of the bill: other figures of its line, and a rupee sign that was read', () => {
	const total = (...l: string[]) => guess(l, '2026-12-20').total;
	expect(total('Grand Total Rs.153.00')).toBe(153);
	expect(total('Total 431.00 UPI Ref 998877')).toBe(431);
	expect(total('Amount payable by 15 Dec 2026', '250.00')).toBe(250);
	const paid = [{ id: 'p', date: '2026-12-14', amount: -153, name: 'X' }];
	// A sign stands before it, or it is the text of a PDF: the first digit is real.
	expect(guess(['Date 14/12/2026', 'Total ₹2153.00'], '2026-12-20', paid)).toMatchObject({ total: 2153, payment: null });
	expect(guess(['Date 14/12/2026', 'Total 2153.00'], '2026-12-20', paid, false)).toMatchObject({ total: 2153, payment: null });
});
