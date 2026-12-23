import { describe, expect, it } from 'vitest';
import { billPatch, patchedReceipt, receiptOf } from './bill-patch.ts';
import { slipLines } from './bill-lines.ts';

const head = { merchant: 'Demo Mart', date: '2026-12-09', total: 330 };
const details = () => ({
	platform: 'Demo App',
	items: [
		{ description: 'Dal', qty: 2, rate: 50, amount: 100, unit: 'kg', hsn: '0713' },
		{ description: 'Soap', qty: 1, amount: 100, original: 120 },
		{ description: 'Chips', qty: 1, amount: 100 }
	],
	fees: [{ label: 'Zero', amount: 0 }, { label: 'Delivery', amount: 20 }],
	taxes: [{ rate: 5, cgst: 5, sgst: 5 }],
	assign: [{ line: 0, people: ['Asha'] }, { line: 1, people: ['Ravi'] }, { line: 2, people: ['Mira'] }],
	warnings: ['parts add to 300.00', 'no date found']
});

describe('billPatch', () => {
	it('sends only what changed', () => {
		expect(billPatch(details(), head, [{ op: 'head', field: 'merchant', value: ' New ' }])).toMatchObject({ merchant: 'New' });
		expect(billPatch({ items: [] }, head, [{ op: 'head', field: 'time', value: '20:15' }])).toEqual({ details: { time: '20:15' } });
		expect(billPatch({ items: [] }, head, [{ op: 'recalc' }])).toBeNull();
	});
	it('quantity and rate lead the amount, an amount leads the rate, and the rest of the item stays', () => {
		const at = (op: any) => billPatch(details(), head, [op])!.details.items[0];
		expect(at({ op: 'item', line: 1, field: 'qty', value: 3 })).toEqual({ description: 'Dal', qty: 3, rate: 50, amount: 150, unit: 'kg', hsn: '0713' });
		expect(at({ op: 'item', line: 1, field: 'rate', value: 60 })).toMatchObject({ rate: 60, amount: 120 });
		expect(at({ op: 'item', line: 1, field: 'amount', value: 90 })).toMatchObject({ rate: 45, amount: 90, qty: 2 });
	});
	it('a quantity on an item with no rate takes the rate from its old amount', () => {
		const p = billPatch(details(), head, [{ op: 'item', line: 2, field: 'qty', value: 2 }])!;
		expect(p.details.items[1]).toMatchObject({ qty: 2, rate: 100, amount: 200, original: 240 });
	});
	it('a new quantity keeps the GST inside the amount, and the total follows', () => {
		// The rate is before GST: 46.61 + 5% = 48.94.
		const bill = { items: [{ description: 'Gum', qty: 1, rate: 46.61, amount: 48.94, original: 50, gst_rate: 5 }, { description: 'Guava', qty: 0.394, rate: 89, amount: 35.07, original: 110 }], round_off: -0.01 };
		const h = { merchant: 'Demo Mart', date: '2026-12-09', total: 84 };
		const two: any = [{ op: 'item', line: 1, field: 'qty', value: 2 }];
		const p = billPatch(bill, h, two, undefined, true)!;
		expect(p.details.items[0]).toMatchObject({ qty: 2, rate: 46.61, amount: 97.88, original: 100 });
		expect(p.total).toBe(132.94);
		// Linked to its payment, or not adding up before: the total is what it was.
		expect(billPatch(bill, h, two)!.total).toBeUndefined();
		expect(billPatch(bill, { ...h, total: 500 }, two, undefined, true)!.total).toBeUndefined();
		// Going back gives the same line.
		expect(billPatch(p.details, h, [{ op: 'item', line: 1, field: 'qty', value: 1 }])!.details.items[0]).toMatchObject({ amount: 48.94, original: 50 });
		// "Check the sums" leaves a rate before GST alone.
		expect(billPatch(bill, h, [{ op: 'recalc' }])).toBeNull();
	});
	it('removing an item keeps every pick on its own item', () => {
		const p = billPatch(details(), head, [{ op: 'item-remove', line: 1 }])!;
		expect(p.details.items.map((i: any) => i.description)).toEqual(['Soap', 'Chips']);
		expect(p.details.assign).toEqual([{ line: 0, people: ['Ravi'] }, { line: 1, people: ['Mira'] }]);
	});
	it('removing items keeps every photo on its own item', () => {
		const photos = (k: number) => k !== 1; // Dal and Chips have one
		const one = billPatch(details(), head, [{ op: 'item-remove', line: 1 }], photos)!;
		expect(one.details.items.map((i: any) => i.photo_line)).toEqual([-1, 2]);
		const two = billPatch({ ...details(), ...one.details }, head, [{ op: 'item-remove', line: 1 }], () => true)!;
		expect(two.details.items.map((i: any) => i.photo_line)).toEqual([2]);
	});
	it('edits the stored charge, not its place on the screen', () => {
		const r = receiptOf(details(), head);
		expect(r.fees).toEqual([{ label: 'Delivery', amount: 20, index: 1 }]);
		const p = billPatch(details(), head, [{ op: 'fee', index: r.fees[0].index, field: 'waived', value: true }])!;
		expect(p.details.fees[1]).toEqual({ label: 'Delivery', amount: 20, waived: true, original: 20 });
		expect(p.details.fees[0]).toEqual({ label: 'Zero', amount: 0 });
	});
	it('changes one tax line and keeps the tax total in step', () => {
		const p = billPatch(details(), head, [{ op: 'tax', rate: 5, key: 'cgst', value: 7 }])!;
		expect(p.details.taxes).toEqual([{ rate: 5, cgst: 7, sgst: 5 }]);
		expect(p.tax_total).toBe(12);
		const gone = billPatch({ items: [], taxes: [{ rate: 5, igst: 5 }] }, head, [{ op: 'tax', rate: 5, key: 'igst', value: null }])!;
		expect(gone.details.taxes).toEqual([]);
	});
	it('drops the note about the sums once they hold, and only that one', () => {
		const p = billPatch(details(), head, [{ op: 'recalc' }])!;
		expect(p.details.warnings).toEqual(['no date found']);
	});
	it('keeps the note while the sums do not hold', () => {
		const p = billPatch(details(), { ...head, total: 500 }, [{ op: 'head', field: 'time', value: '10:00' }])!;
		expect(p.details.warnings).toBeUndefined();
	});
	it('the computed total is what the lines add up to', () => {
		const p = billPatch(details(), { ...head, total: 999 }, [{ op: 'use-computed' }])!;
		expect(p.total).toBe(330);
		const old = billPatch({ ...details(), printed_total: 999 }, { ...head, total: 999 }, [{ op: 'use-computed' }])!;
		expect(old.details.printed_total).toBe(330);
	});
	it('the screen shows the same bill as the server will', () => {
		const r = { id: 'b', ...receiptOf(details(), head), details: details() };
		const next = patchedReceipt(r, billPatch(r.details, head, [{ op: 'item', line: 1, field: 'amount', value: 90 }])!);
		expect(next.items[0]).toMatchObject({ amount: 90, rate: 45 });
		expect(slipLines(next).computed).toBe(320);
		expect(next.platform).toBe('Demo App');
	});
});

describe('a block of another kind', () => {
	const upi = { kind: 'upi', items: [], upi: { ref: '000011112222', remark: '1kg chicken', remark_is: 'note', amount: 24000 } };
	const h = { merchant: 'Demo Poultry', date: '2026-12-09', total: 240 };
	it('keeps the rest of the block, and a remark that names a thing is the item', () => {
		const p = billPatch(upi, h, [{ op: 'block', block: 'upi', set: { remark_is: 'item' } }])!;
		expect(p.details.upi).toEqual({ ...upi.upi, remark_is: 'item' });
		expect(p.details.items).toEqual([{ description: '1kg chicken', amount: 240 }]);
		const back = billPatch({ ...upi, ...p.details }, h, [{ op: 'block', block: 'upi', set: { remark_is: 'note' } }])!;
		expect(back.details.items).toEqual([]);
	});
	it('a typed fare or amount is the total too', () => {
		expect(billPatch(upi, h, [{ op: 'block', block: 'upi', set: { amount: 25050 } }])!.total).toBe(250.5);
		expect(billPatch({ kind: 'train', ticket: { from: 'A' } }, { ...h, total: null }, [{ op: 'block', block: 'ticket', set: { fare: 4500 } }])!.total).toBe(45);
	});
	it('the screen shows it before the server answers', () => {
		const s = { id: 'x', kind: 'salary', total: 10, details: { kind: 'salary', salary: { net: 1000 } } };
		const p = billPatch(s.details, { merchant: '', date: '', total: 10 }, [{ op: 'block', block: 'salary', set: { net: 2000 } }])!;
		expect(patchedReceipt(s, p)).toMatchObject({ total: 20, salary: { net: 2000 } });
	});
});
