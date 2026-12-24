import { describe, expect, it } from 'vitest';
import { csvField, csvFileName, toCsv } from './csv';

const h = { name: (t: any) => t.merchant, account: (t: any) => '••' + t.last4, note: () => '' };

describe('csv export', () => {
	it('quotes commas and quotes, and defuses formulas', () => {
		expect(csvField('Swiggy, Bangalore')).toBe('"Swiggy, Bangalore"');
		expect(csvField('a "b"')).toBe('"a ""b"""');
		expect(csvField('=HYPERLINK("x")')).toBe('"\'=HYPERLINK(""x"")"');
		expect(csvField(-1385.024)).toBe('-1385.02');
	});
	it('writes a header and one line per row, amounts as plain rupees', () => {
		const text = toCsv([{ id: 'a', date: '2026-11-02', merchant: 'Shop, Kochi', amount: -125050.50, bank: 'HDFC', last4: '9876', category: 'Food Out', tracked: true }], h);
		const lines = text.replace('﻿', '').trim().split('\r\n');
		expect(lines[0]).toBe('Date,Name,Amount (₹),Category,Subcategory,Account,Bank,Note,Reviewed,Transfer,Bank text,Id');
		expect(lines[1]).toBe('2026-11-02,"Shop, Kochi",-125050.50,Food Out,,••9876,HDFC,,yes,no,"Shop, Kochi",a');
	});
	it('names the file by the FY of the newest row', () => {
		expect(csvFileName([{ date: '2026-03-31' }], '2026-11-21')).toBe('pennywise-FY25-26-2026-11-21.csv');
		expect(csvFileName([], '2026-04-01')).toBe('pennywise-FY26-27-2026-04-01.csv');
	});
});
