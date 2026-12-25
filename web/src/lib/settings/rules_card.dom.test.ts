// The server leaves empty lists out of a rule. Made-up data only.
import { expect, test, vi } from 'vitest';
import { flushSync, mount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
import { setTransport } from '#lib/p2/client.ts';
import RulesCard from '#lib/shell/RulesCard.svelte';

test('a rule with left-out fields shows and does not break the page', async () => {
	const rule = { id: 'r', name: 'Milk', position: 0, enabled: true, matches: 1, rule: { cond: { payee_contains: ['Shop'] }, act: { reviewed: true } } };
	setTransport(async (u) => new Response(JSON.stringify(u.includes('/rules') ? { rules: [rule] } : {}), { status: 200 }));
	mount(RulesCard, { target: document.body });
	await vi.waitFor(() => expect(document.body.textContent).toContain('Mark reviewed · Shop'));
	expect(document.querySelector('.count')?.getAttribute('aria-label')).toBe('1 payment');
	// A tap opens what it does; the actions are not on the page before.
	const by = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.includes(t));
	expect(by('Remove')).toBeUndefined();
	by('Milk')!.click(); flushSync();
	expect(document.body.textContent).toContain('mark reviewed');
	expect(by('Remove')).toBeTruthy();
	// The form keeps what the rule has.
	by('Change')!.click(); flushSync();
	expect([...document.querySelectorAll<HTMLInputElement>('#rule-form input')].map((i) => i.value).slice(0, 2)).toEqual(['Milk', 'Shop']);
});
