import { describe, expect, it } from 'vitest';
import { checkLine, draftReceipt, billLines, billSum, billValid, parseAmount, receiptCommands, receiptNotes, rowsFromItems } from './bill-lines';

describe('bill lines', () => {
	it('parses amounts liberally', () => {
		expect(parseAmount('1.5k')).toBe(1500);
		expect(parseAmount('₹ 1,200')).toBe(1200);
		expect(parseAmount('2l')).toBe(200000);
		expect(parseAmount('abc')).toBe(null);
		expect(parseAmount('')).toBe(null);
	});
	it('builds widget lines', () => {
		const rows = [
			{ d: ' Milk  ', q: '2', p: '60' },
			{ d: '', q: '1', p: '99' },
			{ d: 'A | B', q: '', p: '1.5k' }
		];
		expect(billLines(rows)).toBe('Milk | 2 | 60\nA B |  | 1500');
		expect(billSum(rows)).toBe(1560);
		expect(billValid(rows)).toBe(true);
		expect(billValid([{ d: ' ', q: '', p: '' }])).toBe(false);
	});
	it('turns one bill into another with ordered commands', () => {
		const before = rowsFromItems([
			{ line: 1, description: 'Milk', qty: 1, amount: 60 },
			{ line: 2, description: 'Bread', qty: null, amount: 45 },
			{ line: 3, description: 'Eggs', qty: 6, amount: 42 }
		]);
		const after = [
			{ line: 1, d: 'Milk', q: '2', p: '120' },
			{ line: 3, d: 'Eggs', q: '6', p: '42' },
			{ d: 'Butter', q: '', p: '55' }
		];
		const cmds = receiptCommands('rcpt-1', before, after, { merchant: 'Shop', date: '2026-11-20', total: '147' }, { merchant: 'Shop', date: '2026-11-20', total: '217' });
		expect(cmds).toEqual([
			['receipt-edit-item', 'rcpt-1', '1', 'qty', '2'],
			['receipt-edit-item', 'rcpt-1', '1', 'amount', '120'],
			['receipt-add-item', 'rcpt-1', 'Butter', '', '', '', '55', ''],
			['receipt-delete-item', 'rcpt-1', '2'],
			['receipt-edit', 'rcpt-1', 'total', '217'],
			['receipt-recalc', 'rcpt-1', 'verify']
		]);
	});
	it('no change, no commands', () => {
		const rows = rowsFromItems([{ line: 1, description: 'Tea', qty: 1, amount: 20 }]);
		const h = { merchant: 'X', date: '', total: '20' };
		expect(receiptCommands('r', rows, rows, h, h)).toEqual([]);
	});
});

import { slipLines } from './bill-lines';

describe('whole bill lines', () => {
	const kottayam = {
		items: [{ amount: 179 }], subtotal: 179, discount: 44, roundOff: 0, printedTotal: 160, total: 160,
		fees: [{ line: 1, label: 'Packaging', amount: 0, original: 9, waived: true }, { line: 2, label: 'Platform fee', amount: 17.98 }],
		taxes: [{ rate: 5, cgst: 3.38, sgst: 3.37 }], workedOut: []
	};
	it('does not take off a discount the prices already hold', () => {
		const s = slipLines({ items: [{ amount: 300 }, { amount: 50 }], discount: 450, printedTotal: 350 });
		expect([s.computed, s.gap, s.discountIncluded, s.ok]).toEqual([350, 0, true, true]);
		const t = slipLines({ items: [{ amount: 105 }], discount: 20, tax: 5, printedTotal: 105 });
		expect([t.gap, t.discountIncluded, t.taxIncluded]).toEqual([0, true, true]);
		expect(slipLines({ items: [{ amount: 100 }], discount: 20, printedTotal: 80 }).discountIncluded).toBe(false);
	});

	it('lists discount, charges, each GST half and adds up to the total', () => {
		const s = slipLines({ ...kottayam, roundOff: 0.27, workedOut: [{ kind: 'round_off', amount: 0.27 }] });
		expect(s.lines.map((l) => l.label)).toEqual(['Items', 'Discount', 'Packaging', 'Platform fee', 'CGST 2.5%', 'SGST 2.5%', 'Round off']);
		expect(s.lines.find((l) => l.label === 'Packaging')!.note).toBe('free');
		expect(s.lines.at(-1)!.workedOut).toBe(true);
		expect(s.ok).toBe(true);
	});
	it('reports the gap when the lines do not add up', () => {
		const s = slipLines(kottayam);
		expect(s.gap).toBe(0.27);
		expect(s.ok).toBe(false);
	});
	it('tax inside the item prices is shown but not added again', () => {
		const s = slipLines({ items: [{ amount: 105 }], subtotal: 100, printedTotal: 105, taxes: [{ rate: 5, cgst: 2.5, sgst: 2.5 }] });
		expect(s.taxIncluded).toBe(true);
		expect(s.ok).toBe(true);
		expect(s.lines.find((l) => l.kind === 'tax')!.note).toBe('in prices');
	});
	it('a plain bill of items has no extra lines', () => {
		expect(slipLines({ items: [{ amount: 50 }, { amount: 25 }], printedTotal: 75 }).lines).toEqual([]);
	});
	it('a bill with no item lines starts from its subtotal (R1-3)', () => {
		const s = slipLines({ items: [], subtotal: 1000, printedTotal: 1180, fees: [{ line: 1, label: 'Fee', amount: 100 }], tax: 80 });
		expect(s.lines[0]).toMatchObject({ label: 'Subtotal', amount: 1000 });
		expect(s.ok).toBe(true);
	});
	it('no "0%" label when the rate is unknown, and odd tax is flagged (R1-4)', () => {
		const s = slipLines({ items: [{ amount: 100 }], printedTotal: 100, taxes: [{ rate: 0, cgst: 23, sgst: 23, igst: 23 }] });
		expect(s.lines.filter((l) => l.kind === 'tax').map((l) => l.label)).toEqual(['CGST', 'SGST', 'IGST']);
		expect(s.taxDoubtful).toBe(true);
		expect(slipLines({ items: [{ amount: 105 }], subtotal: 100, printedTotal: 105, taxes: [{ rate: 5, cgst: 2.5, sgst: 2.5 }] }).taxDoubtful).toBe(false);
	});
	it('a total with nothing under it is an empty bill (R1-24)', () => {
		const s = slipLines({ items: [], printedTotal: 500 });
		expect(s.empty).toBe(true);
		expect(s.lines).toEqual([]);
	});
});

describe('receiptNotes (QA R2-8)', () => {
	it('drops notes the page shows another way', () => {
		const r = { total: 9.83, warnings: ['no grand total could be read', 'parts add to 0.00, the bill says 9.83 (9.83 not explained)'] };
		expect(receiptNotes(r, true)).toEqual([]);
		expect(receiptNotes({ ...r, total: null }, false)).toEqual(['No total could be read. Tap the total to type it.', 'The lines do not add up to the total.']);
	});
	it('puts parser words in plain text and keeps unknown notes', () => {
		expect(receiptNotes({ warnings: ["the local LLM returned nothing - is ollama running?", 'captured at the checkout screen'] }, true)).toEqual([
			'The local reader did not answer, so some fields may be missing.',
			'Captured at the checkout screen.'
		]);
	});
});

describe('itemsFromRows / namedRows', () => {
	it('reads 1,200 and 2k, names a nameless priced row "Item", and never repeats a line number', async () => {
		const { itemsFromRows, namedRows } = await import('./bill-lines');
		const rows = [
			{ line: 1, d: 'Tea', q: '2', p: '1,200' },
			{ d: '', q: '', p: '2k' },
			{ d: 'Cake', q: '', p: '50' },
			{ d: '', q: '', p: '' }
		];
		expect(namedRows(rows).length).toBe(3);
		const it = itemsFromRows(rows);
		expect(it.map((x) => x.amount)).toEqual([1200, 2000, 50]);
		expect(it[1].description).toBe('Item');
		expect(new Set(it.map((x) => x.line)).size).toBe(3);
		const again = itemsFromRows([...rows.slice(0, 1), { line: 1000, d: 'X', q: '', p: '5' }, { d: 'Y', q: '', p: '6' }]);
		expect(again.map((x) => x.line)).toEqual([1, 1000, 1001]);
	});
});

describe('check line and live draft', () => {
	const bill = {
		items: [{ line: 1, description: 'A', qty: 1, amount: 523.81 }, { line: 2, description: 'B', qty: 1, amount: 314.29 }, { line: 3, description: 'C', qty: 2, amount: 323.8 }],
		taxes: [{ rate: 5, cgst: 29.05, sgst: 29.05 }],
		total: 1220
	};
	it('says the parts add up', () => {
		const c = checkLine(slipLines(bill));
		expect(c.ok).toBe(true);
		expect(c.text.startsWith('Parts add to ₹1220')).toBe(true);
	});
	it('says when something is missing or too much', () => {
		expect(checkLine(slipLines({ ...bill, taxes: [], total: 1220 })).text).toBe('₹58.10 not explained: add a charge or a tax');
		expect(checkLine(slipLines({ ...bill, total: 1000 })).text).toContain('more than the bill says');
		expect(checkLine(slipLines({ items: bill.items })).ok).toBe(false);
		expect(checkLine(slipLines({ items: [] })).text).toBe('No total printed on the bill');
	});
	it('a draft follows the typed numbers', () => {
		const rows = [{ line: 1, d: 'A', q: '1', p: '500' }, { d: ' ', q: '', p: '9' }, { d: 'B', q: '2', p: '700' }];
		const d = draftReceipt(bill, rows, { merchant: 'X', date: '2026-12-22', total: '1300' });
		expect(d.items.map((i: any) => i.amount)).toEqual([500, 700]);
		expect(d.items[1].line).toBe(1001);
		expect(slipLines(d).computed).toBe(1258.1);
		expect(checkLine(slipLines(d)).ok).toBe(false);
	});
});
