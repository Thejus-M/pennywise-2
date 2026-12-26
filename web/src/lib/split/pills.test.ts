import { expect, test } from 'vitest';
import { howMuch, inPill, itemParts, pillWidths } from './pills.ts';

test('a part twice as big is twice as wide, the smallest is a circle', () => {
	expect(pillWidths([200, 400], 24)).toEqual([24, 48]);
	expect(pillWidths([100, 100], 24)).toEqual([24, 24]);
	const w = pillWidths([1, 999], 24);
	expect(w[0]).toBe(24);
	expect(w[1]).toBeLessThanOrEqual(24 * 8);
});
test('says how many pieces, else the percent', () => {
	expect(howMuch(400, 600, 3)).toBe('2 of 3');
	expect(howMuch(300, 600, 3)).toBe('50%');
	expect(howMuch(600, 600, 3)).toBe('all 3');
	expect(howMuch(30, 100)).toBe('30%');
	expect(howMuch(100, 100)).toBe('all of it');
});

const bill = { items: [{ line: 1, amount: 600 }], assign: { 1: { people: ['Asha'] } } };
const two = (mine: number, asha: number, detail: any = null) => ({ myShare: mine, people: [{ person: 'Asha', share: asha }], detail });
const of = (ps: any[]) => Object.fromEntries(ps.map((p) => [p.name, Math.round(p.amount)]));
test('a split with no items of its own: the circles follow what each one pays', () => {
	expect(of(itemParts(bill, two(210, 420))[1])).toEqual({ You: 200, Asha: 400 });
	expect(of(itemParts(bill, two(315, 315))[1])).toEqual({ You: 300, Asha: 300 });
});
test('split as a whole by percent, amount or shares', () => {
	for (const mode of ['percent', 'amount', 'shares']) expect(of(itemParts({ ...bill, assign: null }, two(157.5, 472.5, { whole: { mode }, people: ['Asha'], items: [] }))[1])).toEqual({ You: 150, Asha: 450 });
});
test('totals typed over the items count; a saved split of the items is shown as it is', () => {
	const items = [{ line: 1, people: ['You', 'Asha'], mode: 'even', values: {} }];
	expect(of(itemParts(bill, two(210, 420, { people: ['Asha'], items, overrides: { Asha: 420 } }))[1])).toEqual({ You: 200, Asha: 400 });
	expect(of(itemParts(bill, two(315, 315, { people: ['Asha'], items: [{ ...items[0], mode: 'shares', values: { You: 1, Asha: 2 } }] }))[1])).toEqual({ You: 200, Asha: 400 });
});
test('an item of one person stays whole; the shared one takes the difference', () => {
	const b = { items: [{ line: 1, amount: 100 }, { line: 2, amount: 300 }], assign: { 1: { people: ['Asha'], me: false }, 2: { people: ['Asha'] } } };
	const p = itemParts(b, two(100, 300));
	expect(of(p[1])).toEqual({ Asha: 100 });
	expect(of(p[2])).toEqual({ You: 100, Asha: 200 });
});
test('the pill says the pieces, else the percent, and nothing for equal parts', () => {
	expect(inPill(400, [200, 400], 3)).toBe('2');
	expect(inPill(450, [150, 450], 1)).toBe('75%');
	expect(inPill(300, [300, 300], 3)).toBe('');
});

test('an even split by hand with totals that are nearly the same stays even', () => {
	const items = [{ line: 1, people: ['You', 'Asha'], mode: 'even', values: {} }];
	expect(of(itemParts(bill, two(305, 325, { people: ['Asha'], items, overrides: { Asha: 325 } }))[1])).toEqual({ You: 300, Asha: 300 });
});

test('a line with nobody ticked is yours, and the shared line does not pay for it', () => {
	const b = { items: [{ line: 1, amount: 900 }, { line: 2, amount: 100 }] };
	const items = [{ line: 1, people: [], mode: 'even', values: {} }, { line: 2, people: ['You', 'Asha'], mode: 'even', values: {} }];
	const p = itemParts(b, two(940, 60, { people: ['Asha'], items, overrides: { Asha: 60 } }));
	expect(of(p[1])).toEqual({ You: 900 });
	expect(of(p[2]).Asha).toBeGreaterThanOrEqual(50);
});
