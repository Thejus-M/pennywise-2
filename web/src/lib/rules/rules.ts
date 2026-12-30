// Custom rules: the draft the editor edits, the JSON the server takes, and the sentence that
// reads a rule back to the person. Matching itself runs on the server (crates/core/src/rule.rs).

import { dayWords, rupees } from '../format.ts';
export type Cond = {
	account_ids: string[];
	direction: 'in' | 'out' | null;
	payee_contains: string[];
	text_contains: string[];
	amount_min: number | null; // paise
	amount_max: number | null;
	rails: string[];
	day_from: string | null;
	day_to: string | null;
	no_note: boolean;
	added_after: string | null; // set by the server for "new payments only"
};
export type Act = { category_id: string | null; trip_id: string | null; flow: string | null; income_source_id: string | null; reviewed: boolean };
export type Rule = { cond: Cond; act: Act };
export type Names = { accounts: Record<string, string>; categories: Record<string, string>; trips: Record<string, string> };

export const emptyRule = (): Rule => ({
	cond: { account_ids: [], direction: null, payee_contains: [], text_contains: [], amount_min: null, amount_max: null, rails: [], day_from: null, day_to: null, no_note: false, added_after: null },
	act: { category_id: null, trip_id: null, flow: null, income_source_id: null, reviewed: false }
});

/** Words typed with commas or new lines -> a clean list. */
export const words = (s: string): string[] =>
	s
		.split(/[,\n]/)
		.map((w) => w.trim())
		.filter(Boolean);

/** Rupees typed by the person -> paise (null when empty or not a number). */
export const toPaise = (s: string): number | null => {
	const t = s.replace(/[,₹\s]/g, '');
	if (!t) return null;
	const n = Number(t);
	return Number.isFinite(n) && n >= 0 ? Math.round(n * 100) : null;
};

const rs = (p: number) => rupees(p / 100);
const list = (a: string[]) => (a.length <= 2 ? a.join(' or ') : `${a.slice(0, -1).join(', ')} or ${a[a.length - 1]}`);

/** "When SBI ••4999 · money in · from Ravi · between ₹100 and ₹500" */
export function whenText(c: Cond, n: Names): string {
	const out: string[] = [];
	if (c.account_ids.length) out.push(list(c.account_ids.map((id) => n.accounts[id] ?? 'an account')));
	if (c.direction) out.push(c.direction === 'in' ? 'money in' : 'money out');
	if (c.payee_contains.length) out.push(`${c.direction === 'in' ? 'from' : c.direction === 'out' ? 'to' : 'with'} ${list(c.payee_contains)}`);
	if (c.text_contains.length) out.push(`bank text has ${list(c.text_contains)}`);
	if (c.amount_min != null && c.amount_max != null) out.push(`between ${rs(c.amount_min)} and ${rs(c.amount_max)}`);
	else if (c.amount_min != null) out.push(`at least ${rs(c.amount_min)}`);
	else if (c.amount_max != null) out.push(`at most ${rs(c.amount_max)}`);
	if (c.rails.length) out.push(`by ${list(c.rails)}`);
	if (c.no_note) out.push('has no note');
	if (c.day_from || c.day_to) out.push(`${c.day_from ?? 'start'} to ${c.day_to ?? 'now'}`);
	if (c.added_after) out.push(newOnly(c.added_after));
	return out.join(' · ');
}

/** The condition in parts, one for each thing it asks. */
export function partsOf(c: Cond, n: Names): string[] {
	const none = emptyRule().cond;
	const say = (p: Partial<Cond>) => whenText({ ...none, ...p }, n);
	const { payee_contains, direction, ...rest } = c;
	const whom = payee_contains.length ? say({ payee_contains, direction }).split(' · ').slice(direction ? 1 : 0).join(' · ') : '';
	return [
		say({ direction }), whom, say({ text_contains: rest.text_contains }), say({ amount_min: rest.amount_min, amount_max: rest.amount_max }),
		say({ account_ids: rest.account_ids }), say({ rails: rest.rails }), say({ day_from: rest.day_from, day_to: rest.day_to }),
		say({ no_note: rest.no_note }), say({ added_after: rest.added_after })
	].filter(Boolean).map((t) => t.charAt(0).toUpperCase() + t.slice(1));
}

/** The moment is UTC; the day is the one on the person's own clock. */
export function newOnly(at: string): string {
	const d = new Date(at);
	return Number.isNaN(d.getTime()) ? 'only new payments' : `only new payments since ${dayWords(d, d.getFullYear() !== new Date().getFullYear())}`;
}

/** A rule that fits a payment but for one condition (crates/core/src/rule.rs, Miss). */
export type Near = { rule_id: string; name: string; miss: string };
const MISS: Record<string, string> = {
	account: 'is for another account.',
	direction: 'is for money in the other direction.',
	amount: 'is for other amounts.',
	rail: 'is for another way to pay.',
	old: 'works only on new payments. This one came before it.',
	day: 'is for other dates.',
	note: 'is for payments with no note. This one has a note.',
	payee: 'looks for another name.',
	text: 'looks for other words in the bank text.'
};
export const whyText = (miss: string) => MISS[miss] ?? 'does not fit.';

/** "→ Gifts in · add to Goa trip" */
export function doText(a: Act, n: Names): string {
	const out: string[] = [];
	if (a.category_id) out.push(`category ${n.categories[a.category_id] ?? 'a category'}`);
	if (a.trip_id) out.push(`add to ${n.trips[a.trip_id] ?? 'a trip'}`);
	if (a.flow) out.push(`kind ${a.flow}`);
	if (a.reviewed) out.push('mark reviewed');
	return out.join(' · ');
}

/** Why the draft cannot be saved yet, in plain words ('' when it can). */
export function problem(r: Rule, name: string): string {
	const c = r.cond;
	const hasWhen = c.account_ids.length || c.direction || c.payee_contains.length || c.text_contains.length || c.amount_min != null || c.amount_max != null || c.rails.length || c.day_from || c.day_to || c.no_note;
	if (!name.trim()) return 'Give the rule a name.';
	if (!hasWhen) return 'Add at least one condition.';
	if (!(r.act.category_id || r.act.trip_id || r.act.flow || r.act.reviewed)) return 'Choose what the rule does.';
	if (c.amount_min != null && c.amount_max != null && c.amount_min > c.amount_max) return 'The smallest amount is above the largest.';
	return '';
}

/** The body for rule.add / rule.update: empty fields left out. */
export function toBody(r: Rule, name: string) {
	const c = r.cond;
	const cond: Record<string, unknown> = {};
	if (c.account_ids.length) cond.account_ids = c.account_ids;
	if (c.direction) cond.direction = c.direction;
	if (c.payee_contains.length) cond.payee_contains = c.payee_contains;
	if (c.text_contains.length) cond.text_contains = c.text_contains;
	if (c.amount_min != null) cond.amount_min = c.amount_min;
	if (c.amount_max != null) cond.amount_max = c.amount_max;
	if (c.rails.length) cond.rails = c.rails;
	if (c.day_from) cond.day_from = c.day_from;
	if (c.day_to) cond.day_to = c.day_to;
	if (c.no_note) cond.no_note = true;
	const a = r.act;
	const act: Record<string, unknown> = {};
	if (a.category_id) act.category_id = a.category_id;
	if (a.trip_id) act.trip_id = a.trip_id;
	if (a.flow) act.flow = a.flow;
	if (a.income_source_id) act.income_source_id = a.income_source_id;
	if (a.reviewed) act.reviewed = true;
	return { name: name.trim(), cond, act };
}
