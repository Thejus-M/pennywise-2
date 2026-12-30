import { expect, test } from 'vitest';
import { qtyOf, shareModel, shareText } from './share.ts';

test('a shared bill shows how many and the price each', () => {
	const receipt = { items: [{ line: 1, description: 'Paneer Tikka', amount: 480, qty: 2, rate: 240 }, { line: 2, description: 'Naan', amount: 150, qty: 3 }, { line: 3, description: 'Water', amount: 20, qty: 1 }], taxes: [{ rate: 5, cgst: 16.25, sgst: 16.25 }] };
	const m = shareModel('Demo Dhaba', 'Mon, 28-Dec', { paid: 682.5, myShare: 682.5, people: [] }, receipt);
	const t = shareText(m);
	expect(t).toContain('Items (3)');
	expect(t).toContain('Paneer Tikka 2 × ₹240.00 = ₹480.00');
	expect(t).toContain('Naan 3 × ₹50.00 = ₹150.00');
	expect(t).toContain('• Water ₹20.00');
	expect(t).toContain('CGST 2.5%');
	expect(qtyOf({ qty: 1, amount: 20 })).toBe('');
});
