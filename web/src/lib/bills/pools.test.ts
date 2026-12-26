import { expect, test } from 'vitest';
import * as M from '#lib/model/widget.js';
import { limitPools } from './pools.ts';

const c = (bank: string, last4: string, limit: string, owed: string, available = '') => ({ accountId: bank + last4, bank, last4, credit_limit_total: limit, total_outstanding: owed, available_limit: available });
const total = (l: any[]) => M.creditLimitTotal(limitPools(l));

test('two cards share a limit and the third has its own: the shared one counts once', () => {
	const t = total([c('HDFC', '1111', '₹1,00,000.00', '₹20,000.00', '₹50,000.00'), c('HDFC', '2222', '₹1,00,000.00', '₹30,000.00', '₹50,000.00'), c('HDFC', '3333', '₹50,000.00', '₹1,000.00', '₹49,000.00')]);
	expect([t.limit, t.used, t.available, t.pools.length]).toEqual([150000, 51000, 99000, 2]);
	expect(new Set(t.pools.map((p: any) => p.label)).size).toBe(2);
});

test('two SBI cards with the same limit have two limits', () => {
	const t = total([c('SBI', '1111', '₹1,00,000.00', '₹70,000.00'), c('SBI', '2222', '₹1,00,000.00', '₹60,000.00')]);
	expect([t.limit, t.used, t.percent]).toEqual([200000, 130000, 65]);
	expect(t.cards.map((x: any) => x.amount)).toEqual([70000, 60000]);
});

test('owed above the limit is said as such', () => {
	expect(limitPools([c('SBI', '1111', '₹1,00,000.00', '₹1,20,000.00')])[0]).toMatchObject({ over: 20000, used: 120000 });
});

test('two banks with the same last digits both count', () => {
	expect(total([c('HDFC', '1111', '₹1,00,000.00', '₹20,000.00'), c('SBI', '1111', '₹50,000.00', '₹30,000.00')]).limit).toBe(150000);
});
