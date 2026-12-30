// The items of made-up restaurant bills, as this device reads them, and how a split goes over to the full reading.
import { expect, test } from 'vitest';
import { fits, itemsOf } from './items.ts';
import { shopOf } from './guess.ts';
import { carry, picksOf, type Held } from './carry.ts';

const short = (l: string[]) => itemsOf(l).items.map((i) => [i.description, i.qty, i.amount]);

test('a table with quantity, rate and amount; tax is no item', () => {
	const l = ['HOTEL DEMO', '12 Sample Road 682001', 'Bill No: 1042 Table: 7', 'Date: 27/12/2026 20:41', 'Item Qty Rate Amount', 'Chicken Biryani 2 220.00 440.00', 'Butter Naan 6 45.00 270.00', 'Sub Total 710.00', 'CGST 2.5% 17.75', 'SGST 2.5% 17.75', 'Grand Total 745.50'];
	expect(short(l)).toEqual([['Chicken Biryani', 2, 440], ['Butter Naan', 6, 270]]);
	expect(itemsOf(l)).toMatchObject({ sub: 710, total: 745.5 });
	expect(fits(itemsOf(l))).toEqual({ ok: true, sum: 710, left: 0 });
});
test('names over two lines, counted lines, and figures below the name', () => {
	expect(short(['Particulars Qty Rate Amt', 'Tandoori Chicken 1 480 480', '(Full)', 'Roti 8 20 160', 'Total 640'])).toEqual([['Tandoori Chicken (Full)', 1, 480], ['Roti', 8, 160]]);
	expect(short(['Item / Qty x Rate Amount', '1. Fish Curry Meals', '3 x 180.00 540.00', '2. Parotta', '10 x 15.00 150.00', 'Total 690.00'])).toEqual([['Fish Curry Meals', 3, 540], ['Parotta', 10, 150]]);
	expect(short(['Order Summary', '2 x Masala Dosa ₹240.00', 'Delivery Fee ₹35.00', 'Item Total ₹240.00'])).toEqual([['Masala Dosa', 2, 240]]);
});
test('a rupee sign that was read as a digit or as F goes, when the sums say so', () => {
	expect(short(['Cafe', 'Cappuccino 7180.00', 'Cold Coffee 210.00', 'Sandwich 2165.00', 'Subtotal 7555.00', 'Total 2583.00'])).toEqual([['Cappuccino', null, 180], ['Cold Coffee', null, 210], ['Sandwich', null, 165]]);
	expect(short(['Cafe', 'Cappuccino F180.00', 'Subtotal F180.00'])).toEqual([['Cappuccino', null, 180]]);
	expect(short(['Hall', 'Dinner 7180.00', 'Subtotal 7180.00']), 'a real large amount stays').toEqual([['Dinner', null, 7180]]);
});
test('an item that was not found is told by the bill\'s own sum', () => {
	expect(fits(itemsOf(['Item Qty Rate Amount', 'Tea 2 20.00 40.00', 'Sub Total 100.00']))).toEqual({ ok: false, sum: 40, left: 60 });
	expect(itemsOf(['No bill at all', 'only words']).items).toEqual([]);
});

test('the name of the shop: HOTEL is no telephone, and the head of the table is no shop', () => {
	expect(shopOf(['HOTEL DEMO GARDEN', 'Tel 0000'])).toBe('HOTEL DEMO GARDEN');
	expect(shopOf(['Item Qty Rate Amount', 'Tea 2 20.00 40.00'])).not.toBe('Item Qty Rate Amount');
});

const line = (n: number, description: string, amount: number) => ({ line: n, description, amount });
const held: Held = {
	shop: 'Cafe', date: '2026-12-27', total: 630, lines: [line(1, 'Chickn Biryani', 440), line(2, 'Tea', 80), line(3, 'Coffee', 80)],
	draft: { people: ['Asha', 'Ravi'], overrides: {}, items: [
		{ line: 1, people: ['You', 'Asha'], mode: 'even', values: {} },
		{ line: 2, people: ['Ravi'], mode: 'even', values: {} },
		{ line: 3, people: ['You', 'Asha'], mode: 'shares', values: { You: 1, Asha: 3 } }
	] }
};
test('the split goes over by amount and name, in any order', () => {
	const c = carry(held, [line(1, 'Coffee', 80), line(2, 'Chicken Biryani', 440), line(3, 'Tea', 80)], 630);
	expect([c.sure, c.odd]).toEqual([true, []]);
	expect(picksOf(c.draft)).toMatchObject([
		{ line: 1, people: ['Asha'], me: true, mode: 'shares', values: { You: 1, Asha: 3 } },
		{ line: 2, people: ['Asha'], me: true }, { line: 3, people: ['Ravi'], me: false }
	]);
});
test('another total, a new item, a lost one or another amount: the user looks first', () => {
	const all = [line(1, 'Chicken Biryani', 440), line(2, 'Tea', 80), line(3, 'Coffee', 80)];
	expect(carry(held, all, 700).sure).toBe(false);
	expect(carry(held, all.slice(0, 2), 630).sure).toBe(false);
	const more = carry(held, [...all, line(4, 'Water', 30)], 630);
	expect([more.sure, more.odd]).toEqual([false, [4]]);
	expect(more.draft.items[3].people).toEqual([]);
	const other = carry(held, [line(1, 'Chicken Biryani', 420), all[1], all[2]], 630);
	expect([other.sure, other.draft.items[0].people]).toEqual([false, ['You', 'Asha']]);
	// Two of one amount and no name in common: nothing is guessed.
	expect(carry(held, [all[0], line(2, 'Xyz', 80), line(3, 'Qqq', 80)], 630).odd).toEqual([2, 3]);
});

test('the tax of a bill: its parts, once, and never the number of the shop', () => {
	const bill = (...end: string[]) => itemsOf(['Item Qty Rate Amount', 'Dosa 2 50.00 100.00', 'Tea 1 40.00 40.00', ...end]);
	expect(bill('Sub Total 140.00', 'CGST 2.5% 3.50', 'SGST 2.5% 3.50', 'Grand Total 147.00', 'GSTIN 29ABCDE1234F1Z5').tax).toBe(7);
	expect(bill('Total 140.00', 'GST 5% 6.67').tax).toBe(6.67);
	expect(bill('Total 140.00').tax).toBe(0);
});
