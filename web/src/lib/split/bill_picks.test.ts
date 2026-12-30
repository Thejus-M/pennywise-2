import { expect, test } from 'vitest';
import * as S from './state.ts';
import { shareModel, shareText } from './share.ts';

test('the picks saved on a bill alone give a split to share', () => {
	const receipt = { total: 300, items: [{ line: 1, description: 'Pizza', amount: 200 }, { line: 2, description: 'Coke', amount: 100 }], assign: { 1: { people: ['Meera'], me: true }, 2: { people: ['Meera'], me: false } } };
	const lines = S.billLines(receipt, 300);
	const d = { ...S.itemDetail(null, [{ person: 'Meera', share: 0 }], receipt.assign, lines, 300), overrides: {} };
	const res = S.splitState(d, lines, 300)!.res;
	const m = shareModel('Demo Pizza', 'Mon, 28-Dec', { paid: 300, detail: d, myShare: S.minePart(d, lines, res), people: [{ person: 'Meera', share: res.shares.Meera }] }, receipt);
	expect(res.shares.Meera).toBe(200);
	expect(shareText(m)).toContain('Meera');
});
