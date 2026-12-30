// Items that nobody has yet, on a split that is being made.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { test, expect } from 'vitest';
import * as S from './state.ts';
const one = [{ line: 1, description: 'Pizza', amount: 500 }];
const L = [{ line: 1, description: 'Rice', amount: 100 }, { line: 2, description: 'Fish', amount: 300 }];
const blank = (l: any[]): S.Draft => ({ people: [], overrides: {}, items: l.map((x) => ({ line: x.line, people: [], mode: 'even', values: {} })), extras: { mode: 'equal', pct: {} } });
test('one item bill: the picked person is on the item', () => {
	expect(S.pick(blank(one), 1, 'Asha').items[0].people).toEqual(['Asha']);
});
test('minePart with a percent discount', () => {
	let d = S.setExtras(S.pick(blank(L), 1, 'Asha'), 'percent');
	expect([S.minePart(d, L, S.work(d, L, 480)), S.work(d, L, 480).shares.Asha]).toEqual([0, 120]);
});
test('leave me out keeps open lines open', () => {
	const d = S.setIncludeMe(S.pick(blank(L), 1, 'Asha'), false);
	expect(d.items[1].people).toEqual([]);
});

test('a discount bigger than somebody\'s items goes by the prices, as on the server', () => {
	const L2 = [{ line: 1, description: 'Tea', amount: 10 }, { line: 2, description: 'Fish', amount: 300 }];
	const d = S.pick(S.pick(blank(L2), 1, 'You'), 2, 'Asha');
	const w = S.work(d, L2, 100);
	expect([w.mine, w.shares.Asha]).toEqual([3.23, 96.77]);
});
