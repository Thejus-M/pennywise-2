import { describe, expect, it } from 'vitest';
import { billRows } from './snapshot.ts';
import { slipLines } from '../receipts/bill-lines.ts';

const rupees = (m: number) => m / 100;
const rows = {
	items: [
		{ line: 0, name: 'Sample Rice Dish (Quarter)', qty_e6: 1_000_000, rate_minor: 27150, amount_minor: 27150, unit: null, category: 'Food Out', subcategory: 'Dinner' },
		{ line: 1, name: 'Sample Rice Dish (Half)', qty_e6: 1_000_000, rate_minor: 54290, amount_minor: 54290, unit: null, category: null, subcategory: null }
	],
	charges: [
		{ kind: 'fee', label: 'Packing', rate_bps: null, amount_minor: 1000, waived: false },
		{ kind: 'tax', label: 'CGST', rate_bps: 500, amount_minor: 2658, waived: false },
		{ kind: 'tax', label: 'SGST', rate_bps: 500, amount_minor: 2658, waived: false },
		{ kind: 'discount', label: 'Discount', rate_bps: null, amount_minor: -2000, waived: false }
	]
};

describe('billRows', () => {
	it('gives every item qty, rate, amount and category', () => {
		const o = billRows(rows, {}, rupees);
		expect(o.items).toHaveLength(2);
		expect(o.items[0]).toMatchObject({ line: 1, qty: 1, rate: 271.5, amount: 271.5, category: 'Food Out', subcategory: 'Dinner' });
		expect(o.items[1].rate).toBe(542.9);
	});
	it('rebuilds fees, tax slabs and discount for the slip', () => {
		const o = billRows(rows, {}, rupees);
		expect(o.fees).toEqual([{ label: 'Packing', amount: 10, waived: false, line: 0 }]);
		expect(o.taxes).toEqual([{ rate: 5, cgst: 26.58, sgst: 26.58 }]);
		expect(o.discount).toBe(20);
		const s = slipLines(o);
		expect(s.lines.map((l) => l.kind)).toEqual(expect.arrayContaining(['sub', 'discount', 'fee', 'tax']));
	});
	it('falls back to the JSON when the server sends no rows', () => {
		const o = billRows({}, { items: [{ description: 'Tea', qty: 2, rate: 10, amount: 20 }], fees: [{ label: 'Fee', amount: 5 }] }, rupees);
		expect(o.items[0]).toMatchObject({ name: 'Tea', qty: 2, rate: 10, amount: 20 });
		expect(o.fees).toHaveLength(1);
	});
	it('an item that moved shows its own picture, never the one of its new line', () => {
		const row = (line: number, name: string, more = {}) => ({ line, name, amount_minor: 100, photo: true, ...more });
		const d = { items: [{ photo_line: 1 }, { photo_line: -1 }, { photo_line: -1 }, { photo_line: -1 }] };
		const o = billRows({ items: [row(0, 'Soap'), row(1, 'Tea', { photo_no: 1_000_007 }), row(2, 'Oil', { photo: false }), row(3, 'Rice', { page_photo: { id: 'p', line: 0 } })] }, d, rupees).items;
		expect(o.map((x: any) => [x.photo, x.photoId, x.photoLine])).toEqual([[true, undefined, 2], [true, undefined, 1_000_008], [false, undefined, 0], [true, 'p', 1]]);
	});
});
