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
	const m = shareModel('LE DEMO GRILL', 'Wed, 25-Nov', split, receipt);
	it('shows tax and charges when the items do not add up, with the bill parts', () => {
		expect(m.extras).toBe(10);
		expect(billExtras(receipt)).toEqual([{ label: 'CGST 2.5%', amount: 5 }, { label: 'SGST 2.5%', amount: 5 }]);
		expect(m.sharing).toEqual(['You', 'MEERA V']);
		expect(m.extraOf).toEqual({ You: 5, 'MEERA V': 5 });
	});
	it("one person's part adds up to their saved total", () => {
		const p = personPart(m, 'MEERA V');
		expect(p.lines).toEqual([{ description: 'Mandi', qty: null, rate: null, of: 60, n: 2, amount: 30 }, { description: 'Pepsi', qty: null, rate: null, of: 40, n: 1, amount: 40 }]);
		expect(p.lines.reduce((a, l) => a + l.amount, 0) + p.extra).toBe(p.total);
	});
	it('text for one person and for everyone', () => {
		expect(shareText(m, 'MEERA V')).toBe(
			"LE DEMO GRILL · Wed, 25-Nov\nBill ₹110.00\n\nMEERA V's part\n• Mandi (2 people): ₹30.00 of ₹60.00\n• Pepsi: ₹40.00\n• Tax and charges (2 people): ₹5.00 — CGST 2.5% ₹2.50, SGST 2.5% ₹2.50\n\nTotal: ₹75.00"
		);
		expect(shareText(m)).toBe(
			'LE DEMO GRILL · Wed, 25-Nov\nBill ₹110.00\n\nItems (2)\n• Mandi ₹60.00 (2 people) — ₹30.00 each: Me, MEERA\n• Pepsi ₹40.00 — MEERA ₹40.00\n• Tax and charges ₹10.00 (2 people), ₹5.00 each — CGST 2.5% ₹5.00, SGST 2.5% ₹5.00\n\nTotals\nMe: ₹35.00\nMEERA V: ₹75.00\n\nStill to pay: ₹75.00'
		);
	});
});

describe('every shared text adds up', () => {
	const bill = { items: [{ line: 1, description: 'Dal', amount: 100 }, { line: 2, description: 'Rice', amount: 300 }], taxes: [], fees: [{ label: 'Tax', amount: 40 }] };
	const make = (o: any, mine: number, shares: Record<string, number>) => shareModel('Shop', 'Today', { paid: 440, myShare: mine, detail: { people: Object.keys(shares), items: [{ line: 1, people: ['You', 'A', 'B'] }, { line: 2, people: ['A', 'B'] }], overrides: {}, ...o }, people: Object.entries(shares).map(([person, share]) => ({ person, share, settled: false })) }, bill);
	const adds = (m: any, n: string) => { const p = personPart(m, n); return Math.round((p.lines.reduce((a, l) => a + l.amount, 0) + p.extra + p.adjust) * 100) === Math.round(p.total * 100) && (!p.extraParts.length || Math.abs(p.extraParts.reduce((a, x) => a + x.amount, 0) - p.extra) < 0.001); };
	it('tax by what each had: each person has their own part, never ₹0', () => {
		const m = make({ extras: { mode: 'percent', pct: {} } }, 36.66, { A: 201.67, B: 201.67 });
		expect(personPart(m, 'A').extra).toBeGreaterThan(18);
		expect([adds(m, 'A'), adds(m, 'B')]).toEqual([true, true]);
		expect(shareText(m)).toContain('by what each had: Me ₹3.33, A ₹18.33, B ₹18.33');
		expect(shareText(m)).not.toContain('₹0.00');
	});
	it('a typed total: the difference has its own row', () => {
		const m = make({ overrides: { A: 150 } }, 58.1, { A: 150, B: 231.9 });
		expect(adds(m, 'A')).toBe(true);
		expect(shareText(m, 'A')).toMatch(/Change to the agreed total: −₹4\d\.\d\d/);
	});
	it('amounts only, with no lines: no line is given to me', () => {
		const m = shareModel('Shop', 'Today', { paid: 440, myShare: 240, detail: null, people: [{ person: 'A', share: 200, settled: false }] }, bill);
		expect(shareText(m)).not.toContain('Me\n');
		expect(shareText(m, 'A')).toContain('Total: ₹200.00');
		expect(personPart(m, 'A').adjust).toBe(0);
	});
	it('without me: I am not in the totals', () => {
		const m = shareModel('Shop', 'Today', { paid: 440, myShare: 0, detail: { people: ['A'], items: [{ line: 1, people: ['A'] }, { line: 2, people: ['A'] }] }, people: [{ person: 'A', share: 440, settled: false }] }, bill);
		expect(m.people.map((p) => p.name)).toEqual(['A']);
	});
});
