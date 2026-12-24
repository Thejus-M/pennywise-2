/* eslint-disable @typescript-eslint/no-explicit-any */
import { expect, it } from 'vitest';
import { alike, between, credits, reminder } from './people.ts';

const part = (o: any) => ({ id: 'a', txn: 't', date: '2026-12-01', text: 'Shop', amount: 300, of: 900, settled: '', credit: '', ...o });
const asha: any = { id: '1', name: 'Asha', also: ['ASHA K'], owes: 300, count: 2, lastDate: '', parts: [part({}), part({ id: 'b', settled: 'x', amount: 50 })] };
const nameOf = (t: any) => t.name;

it('finds names that look alike, and not only a short word in common', () => {
	const names = ['ASHA K', 'Ashay', 'Nair Asha', 'Ravi K', 'asha'].map((name) => ({ name }));
	expect(alike('Asha', names).map((n) => n.name)).toEqual(['ASHA K', 'Nair Asha']);
	expect(alike('R K', names)).toEqual([]);
});

it('takes payments by any of the names; offers their money first and never a transfer', () => {
	const t = [
		{ id: '1', name: 'Asha K', amount: 100, date: '2026-12-02' },
		{ id: '2', name: 'Shop', amount: 300, date: '2026-12-05' },
		{ id: '3', name: 'Asha K', amount: 300, date: '2026-12-03' },
		{ id: '4', name: 'Asha K', amount: 300, date: '2026-11-03' },
		{ id: '5', name: 'Self', amount: 300, date: '2026-12-04', transferId: 'x>5' },
		{ id: '7', name: 'Ravi', amount: 300, date: '2026-12-04' },
		{ id: '6', name: 'Asha K', amount: -300, date: '2026-12-04' }
	];
	expect(between(['Asha', 'ASHA K'], t, nameOf).map((x) => x.id)).toEqual(['1', '3', '4', '6']);
	expect(credits(asha, [asha.parts[0]], t, nameOf, [asha, { ...asha, id: '2', parts: [part({ credit: '7' })] }]).map((x) => x.id)).toEqual(['3', '1', '2']);
});

it('a reminder has only the open parts', () => {
	const r = reminder(asha, (n) => `₹${n}`, (x) => x.text);
	expect(r).toContain('Shop: ₹300');
	expect(r).toContain('Total: ₹300');
	expect(r).not.toContain('₹50');
});
