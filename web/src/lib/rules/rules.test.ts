import { describe, expect, it } from 'vitest';
import { doText, emptyRule, problem, toBody, toPaise, whenText, whyText, words } from './rules.ts';

const names = { accounts: { a1: 'SBI ••4999' }, categories: { c1: 'Gifts in' }, trips: { t1: 'Goa' } };

describe('custom rules text', () => {
	it('reads a rule as a sentence', () => {
		const r = emptyRule();
		r.cond.account_ids = ['a1'];
		r.cond.direction = 'in';
		r.cond.payee_contains = ['Ravi'];
		r.cond.amount_min = 10000;
		r.act.category_id = 'c1';
		r.act.trip_id = 't1';
		expect(whenText(r.cond, names)).toBe('SBI ••4999 · money in · from Ravi · at least ₹100.00');
		expect(doText(r.act, names)).toBe('category Gifts in · add to Goa');
	});
	it('says what keeps a payment out', () => {
		const r = emptyRule();
		r.cond.direction = 'in';
		r.cond.no_note = true;
		r.cond.added_after = '2020-12-21T04:48:29.170Z';
		expect(whenText(r.cond, names)).toBe('money in · has no note · only new payments since 21 Dec 2020');
		// The server sets the moment, never the form.
		expect(toBody(r, 'x').cond).toEqual({ direction: 'in', no_note: true });
		expect(whyText('note')).toContain('has a note');
	});
	it('says why a draft cannot be saved', () => {
		const r = emptyRule();
		expect(problem(r, '')).toMatch(/name/);
		expect(problem(r, 'x')).toMatch(/condition/);
		r.cond.direction = 'out';
		expect(problem(r, 'x')).toMatch(/what the rule does/);
		r.act.reviewed = true;
		expect(problem(r, 'x')).toBe('');
		r.cond.amount_min = 500;
		r.cond.amount_max = 100;
		expect(problem(r, 'x')).toMatch(/smallest/);
	});
	it('turns typed words and rupees into the server shape', () => {
		expect(words('Ravi, asha\n gift ,')).toEqual(['Ravi', 'asha', 'gift']);
		expect(toPaise('₹1,250.50')).toBe(125050);
		expect(toPaise('')).toBeNull();
		const r = emptyRule();
		r.cond.direction = 'in';
		r.act.category_id = 'c1';
		expect(toBody(r, ' Gifts ')).toEqual({ name: 'Gifts', cond: { direction: 'in' }, act: { category_id: 'c1' } });
	});
});
