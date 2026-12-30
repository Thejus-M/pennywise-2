// The server leaves empty lists out of a rule. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
import { setTransport } from '#lib/p2/client.ts';
import RulesCard from '#lib/shell/RulesCard.svelte';

beforeEach(() => { document.body.innerHTML = ''; });

test('a row says "no note" and "only new payments", and opens the rule to old ones; a lost category shows', async () => {
	const sent: any[] = [];
	const cond = { direction: 'in', no_note: true, added_after: '2020-12-21T04:48:29.170Z' };
	const rules = [
		{ id: 'r', name: 'Settle', position: 0, enabled: true, matches: 1, hidden: true, rule: { cond, act: { category_id: 'c' } } },
		{ id: 'q', name: 'Lost', position: 1, enabled: true, matches: 0, broken: true, rule: { cond: { payee_contains: ['Shop'] }, act: { category_id: 'gone' } } }
	];
	setTransport(async (u, o) => {
		if (u.includes('/commands')) sent.push(JSON.parse(String(o?.body)));
		return new Response(JSON.stringify(u.includes('/rules') ? { rules } : u.includes('/categories') ? { categories: [{ id: 'c', name: 'Received' }] } : {}), { status: 200 });
	});
	mount(RulesCard, { target: document.body });
	await vi.waitFor(() => expect(document.body.textContent).toContain('Only new payments since 21-Dec-20'));
	expect(document.body.textContent).toContain('Its category was removed');
	const by = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.includes(t));
	expect([...document.querySelectorAll('li')][0].querySelectorAll('.chip').length).toBe(4); // three conditions, one result
	expect([...document.querySelectorAll('li')][0].textContent).toMatch(/If.*Money in.*Has no note.*Then.*Received/);
	expect(document.body.textContent).toContain('This category is hidden. The rule still puts payments in it.');
	(document.querySelector('[aria-label="More for Settle"]') as HTMLElement).click(); flushSync();
	by('Use on old payments too')!.click();
	await vi.waitFor(() => expect(sent).toHaveLength(1));
	expect(sent[0].name).toBe('rule.update');
	expect(sent[0].args).toEqual({ id: 'r', name: 'Settle', cond: { direction: 'in', no_note: true }, act: { category_id: 'c' }, from_now: false });
});

test('a rule with left-out fields shows and does not break the page', async () => {
	const rule = { id: 'r', name: 'Milk', position: 0, enabled: true, matches: 1, rule: { cond: { payee_contains: ['Shop'] }, act: { reviewed: true } } };
	setTransport(async (u) => new Response(JSON.stringify(u.includes('/rules') ? { rules: [rule] } : {}), { status: 200 }));
	mount(RulesCard, { target: document.body });
	await vi.waitFor(() => expect(document.body.textContent).toContain('With Shop'));
	expect(document.querySelector('.txt .sub')?.textContent).toBe('1 payment');
	// A tap opens what it does; the actions are not on the page before.
	const by = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.includes(t));
	expect(by('Remove')).toBeUndefined();
	expect(document.body.textContent).toContain('Mark reviewed');
	(document.querySelector('[aria-label="More for Milk"]') as HTMLElement).click(); flushSync();
	expect(by('Remove')).toBeTruthy();
	// The form keeps what the rule has.
	by('Change')!.click(); flushSync();
	expect([...document.querySelectorAll<HTMLInputElement>('#rule-form input')].map((i) => i.value).slice(0, 2)).toEqual(['Milk', 'Shop']);
});
