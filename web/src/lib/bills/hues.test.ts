import { expect, test } from 'vitest';
import { byBank, cardHues } from './hues.ts';
const c = (accountId: string, bank: string) => ({ accountId, bank });

test('a card has the colour of its bank, and two cards of one bank are not the same', () => {
	const h = cardHues([c('b', 'ICICI'), c('a', 'ICICI'), c('x', 'AXIS'), c('z', 'OTHER')]);
	expect([h.get('a'), h.get('x')]).toEqual(['var(--bank-icici)', 'var(--bank-axis)']);
	expect(h.get('b')).toMatch(/^color-mix.*--bank-icici/);
	expect(new Set(h.values()).size).toBe(4);
	// The order of the cards changes with what is used: the colours do not.
	expect(cardHues([c('a', 'ICICI'), c('b', 'ICICI')]).get('b')).toBe(h.get('b'));
});
test('cards of one bank stand together', () => {
	expect(byBank([c('1', 'ICICI'), c('2', 'AXIS'), c('3', 'ICICI')]).map((x) => x.accountId)).toEqual(['1', '3', '2']);
});
