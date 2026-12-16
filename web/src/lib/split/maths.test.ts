// The same cases as the widget's tests (tests/test_split_shares_js.py, tests/test_cashew_split_import_js.py):
// both apps must give the same numbers.
import { describe, expect, it } from 'vitest';
import {
	cashewSplitToDetail,
	lineShares,
	matchPersonName,
	parseCashewSplit,
	personInitials,
	splitColor,
	splitBreakdown,
	splitShares
} from './maths';

const ITEMS = [
	{ line: 1, amount: 60 },
	{ line: 2, amount: 40 }
];
const shares = (detail: any, paid = 110): any => splitShares(ITEMS, detail, paid);

describe('splitShares', () => {
	it('even, with tax and charges shared equally', () => {
		const r = shares({ people: ['A'], items: [{ line: 1, people: ['You', 'A'] }, { line: 2, people: ['A'] }] });
		expect([r.shares, r.mine, r.extras, r.ok]).toEqual([{ A: 75 }, 35, 10, true]);
	});
	it('percent, shares, and a line nobody ticked is mine', () => {
		let r = shares({ people: ['A', 'B'], items: [{ line: 1, people: ['A', 'B'], mode: 'percent', values: { A: 75, B: 25 } }] });
		expect([r.shares, r.mine, r.unassigned]).toEqual([{ A: 50, B: 20 }, 40, 1]);
		r = shares({ people: ['A'], items: [{ line: 1, people: ['You', 'A'], mode: 'shares', values: { You: 1, A: 2 } }, { line: 2, people: ['You'] }] });
		expect([r.shares, r.mine]).toEqual([{ A: 45 }, 65]);
	});
	it('₹ mode: a real gap is reported; rounding is not', () => {
		let r = shares({ people: ['A'], items: [{ line: 1, people: ['You', 'A'], mode: 'amount', values: { You: 20, A: 30 } }, { line: 2, people: ['You'] }] });
		expect(r.lineErrors).toEqual({ 1: 10 });
		expect(r.ok).toBe(false);
		r = shares({ people: ['A'], items: [{ line: 1, people: ['You', 'A'], mode: 'amount', values: { You: 30.03, A: 30.03 } }, { line: 2, people: ['You'] }] });
		expect([r.lineErrors, r.ok]).toEqual([{}, true]);
	});
	it('typed totals keep the paid amount; an imported split is never blocked by its lines', () => {
		const d: any = { people: ['A', 'B'], items: [{ line: 1, people: ['You', 'A', 'B'] }, { line: 2, people: ['You', 'A', 'B'] }], overrides: { A: 50 } };
		let r = shares(d);
		expect(r.shares.A).toBe(50);
		expect(r.mine + r.shares.A + r.shares.B).toBeCloseTo(110);
		d.overrides = { A: 200 };
		expect(shares(d).ok).toBe(false);
		r = shares({ people: ['A'], overrides: { A: 50 }, items: [{ line: 1, people: ['You', 'A'], mode: 'amount', values: { You: 10, A: 20 } }] });
		expect([r.ok, r.allFixed, r.shares.A, r.mine]).toEqual([true, true, 50, 60]);
	});
	it('adds up to the paid amount to the paisa', () => {
		const r = shares({ people: ['A', 'B'], items: [{ line: 1, people: ['You', 'A', 'B'] }, { line: 2, people: ['You', 'A', 'B'] }] }, 100.01);
		expect(r.mine + r.shares.A + r.shares.B).toBeCloseTo(100.01, 2);
	});
});

describe('lineShares', () => {
	const d = {
		items: [
			{ line: 2, people: ['P', 'AV'], mode: 'even' },
			{ line: 3, people: ['You', 'A'], mode: 'amount', values: { You: 14.55, A: 145.45 } },
			{ line: 4, people: ['A', 'B'], mode: 'shares', values: { A: 2, B: 1 } }
		]
	};
	it('each person with ₹ and % of one line', () => {
		expect(lineShares(d, 2, 580)).toEqual([{ name: 'P', amount: 290, pct: 50 }, { name: 'AV', amount: 290, pct: 50 }]);
		expect(lineShares(d, 3, 160).map((x: any) => x.pct)).toEqual([90.9, 9.1]);
		expect(lineShares(d, 4, 90).map((x: any) => [x.name, x.amount])).toEqual([['A', 60], ['B', 30]]);
		expect(lineShares(d, 9, 100)).toEqual([]);
	});
});

const TEXT = `Summary
Total  •  ₹3,247
 - - -
Meera  •  ₹312.91
Creamycheese Mandi (Special) (Quarter): ₹285
Pepsi 750ml: ₹14.55 / ₹160
CGST: ₹6.68 / ₹73.50
SGST : ₹6.68 / ₹73.50
 - - -
Arjuun  •  ₹317.91
Creamy Afghani Mandi (Spl) (Half): ₹290 / ₹580
Pepsi 750ml: ₹14.55 / ₹160
CGST: ₹6.68 / ₹73.50
 - - -
Sanjay  •  ₹317.91
Creamy Afghani Mandi (Spl) (Half): ₹290 / ₹580
Pepsi 750ml: ₹14.55 / ₹160
 - - -
`;

describe('Cashew split import', () => {
	it('reads the Summary', () => {
		const p: any = parseCashewSplit(TEXT);
		expect(p.total).toBe(3247);
		expect(p.people.map((x: any) => [x.name, x.total, x.items.length])).toEqual([['Meera', 312.91, 4], ['Arjuun', 317.91, 3], ['Sanjay', 317.91, 2]]);
		expect(p.people[1].items[0]).toEqual({ name: 'Creamy Afghani Mandi (Spl) (Half)', share: 290, of: 580 });
		expect(parseCashewSplit('hello')).toBeNull();
	});
	it('keeps every total and maps the lines', () => {
		const lines = [
			{ line: 1, description: 'Creamycheese Mandi (Special) (Quarter)', amount: 285 },
			{ line: 2, description: 'CREAMY AFGHANI MANDI (SPL) (HALF)', amount: 580 },
			{ line: 3, description: 'Pepsi 750ml', amount: 160 },
			{ line: 4, description: 'Water', amount: 20 }
		];
		const d: any = cashewSplitToDetail(parseCashewSplit(TEXT), lines, 'Meera');
		expect(d.people).toEqual(['Arjuun', 'Sanjay']);
		expect(d.overrides).toEqual({ Arjuun: 317.91, Sanjay: 317.91 });
		const by: any = Object.fromEntries(d.items.map((i: any) => [i.line, i]));
		expect(by[1].people).toEqual(['You']);
		expect(by[2].values).toEqual({ Arjuun: 290, Sanjay: 290 });
		expect(by[3].values).toEqual({ You: 14.55, Arjuun: 14.55, Sanjay: 14.55 });
		expect([by[4].people, d.matched]).toEqual([['You'], 3]);
	});
	it('matches short names to the people list', () => {
		const people = ['A KIRAN DAVID', 'ARJUN S', 'MEERA V', 'VIVEK A R', 'Ashwin'];
		expect(matchPersonName('David', people)).toBe('A KIRAN DAVID');
		expect(matchPersonName('Arjuun', people)).toBe('ARJUN S');
		expect(matchPersonName('meera', people)).toBe('MEERA V');
		expect(matchPersonName('Vivek AR', people)).toBe('VIVEK A R');
		expect(matchPersonName('Bat', people)).toBe('');
	});
});

describe('colours and initials', () => {
	it('everyone in a split gets a different colour', () => {
		const order = ['You', 'MEERA V', 'ARJUN S', 'Sanjay', 'NIKHIL THOMAS MATHEW', 'Tharun', 'RIYA B JOHN', 'Bat', 'Kabir', 'A KIRAN DAVID', 'VIVEK A R'];
		expect(new Set(order.map((n) => splitColor(n, order))).size).toBe(order.length);
		expect(personInitials('ashwin k')).toBe('AK');
	});
});

describe('clubs and breakdown', () => {
	const items = [
		{ line: 1, amount: 300 },
		{ line: 2, amount: 150 },
		{ line: 3, amount: 100 }
	];
	const club = { id: 'c1', name: 'Mandi', lines: [1, 2] };
	it('a club splits as one line (even)', () => {
		const r: any = splitShares(items, { people: ['A', 'B'], clubs: [club], items: [{ line: 'c1', people: ['You', 'A', 'B'] }, { line: 3, people: ['You'] }] }, 550);
		expect([r.shares, r.mine]).toEqual([{ A: 150, B: 150 }, 250]);
	});
	it('a club in ₹ mode, and lineShares of a member line is in proportion', () => {
		const d: any = { people: ['A'], clubs: [club], items: [{ line: 'c1', people: ['You', 'A'], mode: 'amount', values: { You: 150, A: 300 } }] };
		const r: any = splitShares(items, d, 550);
		expect([r.shares.A, r.mine, r.ok]).toEqual([300, 250, true]);
		expect(lineShares(d, 2, 150).map((x: any) => [x.name, x.amount])).toEqual([['A', 100], ['You', 50]]);
	});
	it('no clubs: the same as before', () => {
		const d: any = { people: ['A'], items: [{ line: 1, people: ['You', 'A'] }] };
		expect(splitShares(items, d, 550)).toEqual(splitShares(items, { ...d, clubs: [] }, 550));
	});
	it('breakdown adds up to the share, extras by label', () => {
		const d: any = { people: ['A', 'B'], items: [{ line: 1, people: ['A'] }, { line: 2, people: ['B'] }, { line: 3, people: ['You', 'A', 'B'] }] };
		const x = [{ label: 'CGST', amount: 13.75 }, { label: 'SGST', amount: 13.75 }, { label: 'Round off', amount: 0.5 }];
		const b: any = splitBreakdown(items, d, 578, 'A', x);
		const sum = b.lines.reduce((s: number, l: any) => s + l.amount, 0) + b.extras.reduce((s: number, l: any) => s + l.amount, 0) + b.adjust;
		expect(sum).toBeCloseTo(b.total, 2);
		expect(b.total).toBe((splitShares(items, d, 578) as any).shares.A);
		expect(b.extras.map((e: any) => e.label)).toEqual(['CGST', 'SGST', 'Round off']);
		expect(b.extraEach).toBeCloseTo(28 / 3, 2);
	});
});
