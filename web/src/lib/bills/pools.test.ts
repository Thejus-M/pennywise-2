import { expect, test } from 'vitest';
import { canShare, limitTotal } from './pools.ts';

const c = (bank: string, last4: string, limit: string, owed: string, available = '') => ({ accountId: bank + last4, bank, last4, credit_limit_total: limit, total_outstanding: owed, available_limit: available });
const total = limitTotal;

test('two cards share a limit and the third has its own: the shared one counts once', () => {
	const t = total([c('HDFC', '1111', '₹1,00,000.00', '₹20,000.00', '₹50,000.00'), c('HDFC', '2222', '₹1,00,000.00', '₹30,000.00', '₹50,000.00'), c('HDFC', '3333', '₹50,000.00', '₹1,000.00', '₹49,000.00')]);
	expect([t.limit, t.used, t.available, t.pools.length]).toEqual([150000, 51000, 99000, 2]);
	expect(new Set(t.pools.map((p: any) => p.key)).size).toBe(2);
});

test('two SBI cards with the same limit have two limits', () => {
	const t = total([c('SBI', '1111', '₹1,00,000.00', '₹70,000.00'), c('SBI', '2222', '₹1,00,000.00', '₹60,000.00')]);
	expect([t.limit, t.used, t.percent]).toEqual([200000, 130000, 65]);
	expect(t.cards.map((x: any) => x.amount)).toEqual([70000, 60000]);
});

test('owed above the limit is said as such', () => {
	expect(total([c('SBI', '1111', '₹1,00,000.00', '₹1,20,000.00')]).pools[0]).toMatchObject({ over: 20000, used: 120000 });
});

test('two banks with the same last digits both count', () => {
	const t = total([c('HDFC', '1111', '₹1,00,000.00', '₹20,000.00'), c('SBI', '1111', '₹50,000.00', '₹30,000.00')]);
	expect([t.limit, t.cards.map((x: any) => [x.accountId, x.last4, x.amount])]).toEqual([150000, [['HDFC1111', '1111', 20000], ['SBI1111', '1111', 30000]]]);
});

test('a shared limit stays one when the bank tells its rest at two times, or for one card only', () => {
	for (const rest of ['₹49,000.00', '']) {
		const t = total([c('HDFC', '1111', '₹1,00,000.00', '₹20,000.00', '₹50,000.00'), c('HDFC', '2222', '₹1,00,000.00', '₹30,000.00', rest)]);
		expect([t.limit, t.used]).toEqual([100000, 50000]);
	}
});

test('two cards that each tell their own rest have two limits', () => {
	const t = total([c('ICICI', '1111', '₹1,00,000.00', '₹20,000.00', '₹80,000.00'), c('ICICI', '2222', '₹1,00,000.00', '₹60,000.00', '₹40,000.00')]);
	expect([t.limit, t.used]).toEqual([200000, 80000]);
});

test('two equal limits stay two when one card owes nothing, is paid since, or has a spend that waits', () => {
	for (const [a, b, used] of [
		[['₹20,000.00', '₹80,000.00'], ['₹0.00', '₹1,00,000.00'], 20000],
		[['₹20,000.00', '₹80,000.00'], ['₹10,000.00', '₹40,000.00'], 80000],
		[['₹20,000.00', '₹75,000.00'], ['₹60,000.00', '₹40,000.00'], 85000],
		[['₹20,000.00', '₹80,000.00'], ['₹500.00', '₹60,000.00'], 60000]
	] as any[]) {
		const t = total([c('ICICI', '1111', '₹1,00,000.00', a[0], a[1]), c('ICICI', '2222', '₹1,00,000.00', b[0], b[1])]);
		expect([t.limit, t.used]).toEqual([200000, used]);
	}
});

test('a shared limit stays one when the page of one card is older', () => {
	const t = total([c('HDFC', '1111', '₹1,00,000.00', '₹20,000.00', '₹70,000.00'), c('HDFC', '2222', '₹1,00,000.00', '₹30,000.00', '₹50,000.00')]);
	expect(t.limit).toBe(100000);
});

test('a bank that shows only the rest: the limit is worked out, up to the next thousand', async () => {
	const { limitFromRest } = await import('./pools.ts');
	expect(limitFromRest(930_000, 70_000)).toBe(1_000_000);
	expect(limitFromRest(925_000, 70_000)).toBe(1_000_000);
	expect(limitFromRest(1_000_000, -5_000)).toBe(1_000_000);
	expect(limitFromRest(null, 70_000)).toBeNull();
	expect(limitFromRest(300_000, null), 'the page did not say what was owed then').toBeNull();
});

const with_ = (x: any, sharesLimit: string | undefined) => ({ ...x, sharesLimit });
test('the user says that two cards share a limit: it counts once, also when each page tells its own rest', () => {
	// ICICI: one card holds 40, the other owes 4,000, and both print the whole limit.
	const one = c('ICICI', '1111', '₹1,00,000.00', '- ₹40.00', '₹1,00,040.00'), two = c('ICICI', '2222', '₹1,00,000.00', '₹4,000.00', '₹96,000.00');
	const apart = total([one, two]);
	expect(canShare([one, two], apart.pools).length, 'it is asked').toBe(apart.pools.length > 1 ? 1 : 0);
	const cards = [with_(one, 'x'), with_(two, 'x')];
	const t = total(cards);
	expect([t.limit, t.used, t.available, t.pools.length, t.pools[0].how]).toEqual([100000, 4000, 96000, 1, 'said']);
	expect(canShare(cards, t.pools)).toEqual([]);
	// Not shared after all: two limits, and the question is there again.
	const own = [with_(one, ''), with_(two, '')];
	expect(total(own).limit).toBe(200000);
	expect(canShare(own, total(own).pools).length).toBe(1);
});

test('a card with no limit on its page takes the only limit of its bank, but not at SBI', () => {
	const t = total([c('ICICI', '1111', '₹1,00,000.00', '₹4,000.00', '₹96,000.00'), c('ICICI', '2222', '', '₹1,000.00')]);
	expect([t.limit, t.used, t.pools.length, t.pools[0].members.length, t.pools[0].how]).toEqual([100000, 5000, 1, 2, 'guess']);
	expect(total([c('SBI', '1111', '₹1,00,000.00', '₹4,000.00'), c('SBI', '2222', '', '₹1,000.00')]).pools[0].members.length).toBe(1);
	expect(total([with_(c('ICICI', '1111', '₹1,00,000.00', '₹4,000.00'), ''), with_(c('ICICI', '2222', '', '₹1,000.00'), '')]).pools[0].members.length).toBe(1);
});
