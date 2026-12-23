import { describe, expect, it } from 'vitest';
import { answered, deliveryOf, targetOf, type Delivery } from './delivery.ts';

const d = (x: Partial<Delivery> = {}): Delivery => ({ txnId: null, billId: 'b1', state: 'waiting', dueOn: '2026-12-20', ask: true, byUser: false, name: 'Demo Shop', boughtOn: '2026-12-13', amount: 100, ...x });

describe('orders on their way', () => {
	it('finds one by its payment, or by its bill when no payment is named', () => {
		const list = [d(), d({ txnId: 't2', billId: 'b2' })];
		expect(deliveryOf(list, { txnId: 't2', billId: 'b2' })).toBe(list[1]);
		expect(deliveryOf(list, { billId: 'b1' })).toBe(list[0]);
		expect(deliveryOf(list, { txnId: 't9' })).toBeNull();
		expect(deliveryOf([d({ billId: null, txnId: 't1' })], {})).toBeNull();
		expect(targetOf(list[1])).toEqual({ txnId: 't2' });
		expect(targetOf(list[0])).toEqual({ billId: 'b1' });
	});
	it('shows an answer at once, on that order only', () => {
		const list = [d(), d({ billId: 'b2' })];
		const got = answered(list, { billId: 'b1' }, 'received');
		expect(got[0]).toMatchObject({ state: 'received', ask: false });
		expect(got[1]).toBe(list[1]);
		expect(answered(list, { billId: 'b1' }, 'not_yet')[0]).toMatchObject({ state: 'waiting', ask: false });
		expect(answered(list, { billId: 'b1' }, 'date', '2026-12-30')[0]).toMatchObject({ dueOn: '2026-12-30', ask: false });
	});
});
