import { describe, expect, it } from 'vitest';
import { billRows } from './snapshot.ts';
import { slipLines } from '../receipts/bill-lines.ts';

const rupees = (m: number) => m / 100;
const rows = {
	items: [
		{ line: 0, name: 'Beef Rib Mandi (Quarter)', qty_e6: 1_000_000, rate_minor: 33000, amount_minor: 33000, unit: null, category: 'Food Out', subcategory: 'Dinner' },
		{ line: 1, name: 'Beef Rib Mandi (Half)', qty_e6: 1_000_000, rate_minor: 65000, amount_minor: 65000, unit: null, category: null, subcategory: null }
	],
	charges: [
		{ kind: 'fee', label: 'Packing', rate_bps: null, amount_minor: 1000, waived: false },
		{ kind: 'tax', label: 'CGST', rate_bps: 500, amount_minor: 4375, waived: false },
		{ kind: 'tax', label: 'SGST', rate_bps: 500, amount_minor: 4375, waived: false },
		{ kind: 'discount', label: 'Discount', rate_bps: null, amount_minor: -2000, waived: false }
	]
};

describe('billRows', () => {
	it('gives every item qty, rate, amount and category', () => {
		const o = billRows(rows, {}, rupees);
		expect(o.items).toHaveLength(2);
		expect(o.items[0]).toMatchObject({ line: 1, qty: 1, rate: 330, amount: 330, category: 'Food Out', subcategory: 'Dinner' });
		expect(o.items[1].rate).toBe(650);
	});
	it('rebuilds fees, tax slabs and discount for the slip', () => {
		const o = billRows(rows, {}, rupees);
		expect(o.fees).toEqual([{ label: 'Packing', amount: 10, waived: false, line: 0 }]);
		expect(o.taxes).toEqual([{ rate: 5, cgst: 43.75, sgst: 43.75 }]);
		expect(o.discount).toBe(20);
		const s = slipLines(o);
		expect(s.lines.map((l) => l.kind)).toEqual(expect.arrayContaining(['sub', 'discount', 'fee', 'tax']));
	});
	it('falls back to the JSON when the server sends no rows', () => {
		const o = billRows({}, { items: [{ description: 'Tea', qty: 2, rate: 10, amount: 20 }], fees: [{ label: 'Fee', amount: 5 }] }, rupees);
		expect(o.items[0]).toMatchObject({ name: 'Tea', qty: 2, rate: 10, amount: 20 });
		expect(o.fees).toHaveLength(1);
	});
});
