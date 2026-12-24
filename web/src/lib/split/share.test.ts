import { describe, expect, it } from 'vitest';
import { billExtras, personPart, shareModel, shareText } from './share';

const receipt = {
	items: [
		{ line: 1, description: 'Mandi', amount: 60 },
		{ line: 2, description: 'Pepsi', amount: 40 }
	],
	taxes: [{ rate: 5, cgst: 5, sgst: 5, igst: 0, cess: 0 }],
	fees: [{ label: 'Facilitation Fee', amount: 0, waived: true }]
};
const split = {
	myShare: 35,
	paid: 110,
	detail: { people: ['MEERA V'], items: [{ line: 1, people: ['You', 'MEERA V'] }, { line: 2, people: ['MEERA V'] }] },
	people: [{ person: 'MEERA V', share: 75, settled: false }]
};

describe('share', () => {
	const m = shareModel('LE TAIZZ', 'Wed, 25-Nov', split, receipt);
	it('shows tax and charges when the items do not add up, with the bill parts', () => {
		expect(m.extras).toBe(10);
		expect(billExtras(receipt)).toEqual([{ label: 'CGST 2.5%', amount: 5 }, { label: 'SGST 2.5%', amount: 5 }]);
		expect(m.sharing).toEqual(['You', 'MEERA V']);
		expect(m.extraEach).toBe(5);
	});
	it("one person's part adds up to their saved total", () => {
		const p = personPart(m, 'MEERA V');
		expect(p.lines).toEqual([{ description: 'Mandi', of: 60, n: 2, amount: 30 }, { description: 'Pepsi', of: 40, n: 1, amount: 40 }]);
		expect(p.lines.reduce((a, l) => a + l.amount, 0) + p.extra).toBe(p.total);
	});
	it('text for one person and for everyone', () => {
		expect(shareText(m, 'MEERA V')).toBe(
			"LE TAIZZ · Wed, 25-Nov\nBill ₹110.00\n\nMEERA V's part\n• Mandi (2 people): ₹30.00 of ₹60.00\n• Pepsi: ₹40.00\n• Tax and charges (2 people): ₹5.00 — CGST 2.5% ₹2.50, SGST 2.5% ₹2.50\n\nTotal: ₹75.00"
		);
		expect(shareText(m)).toBe(
			'LE TAIZZ · Wed, 25-Nov\nBill ₹110.00\n\nItems\n• Mandi ₹60.00 (2 people) — ₹30.00 each: Me, MEERA\n• Pepsi ₹40.00 — MEERA ₹40.00\n• Tax and charges ₹10.00 (2 people), ₹5.00 each — CGST 2.5% ₹5.00, SGST 2.5% ₹5.00\n\nTotals\nMe: ₹35.00\nMEERA V: ₹75.00\n\nStill to pay: ₹75.00'
		);
	});
});
