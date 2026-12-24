// The server leaves empty lists out of a rule. Made-up data only.
import { expect, test, vi } from 'vitest';
import { mount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn() }));
import { setTransport } from '#lib/p2/client.ts';
import RulesCard from '#lib/shell/RulesCard.svelte';

test('a rule with left-out fields shows and does not break the page', async () => {
	const rule = { id: 'r', name: 'Milk', position: 0, enabled: true, matches: 1, rule: { cond: { payee_contains: ['Shop'] }, act: { reviewed: true } } };
	setTransport(async (u) => new Response(JSON.stringify(u.includes('/rules') ? { rules: [rule] } : {}), { status: 200 }));
	mount(RulesCard, { target: document.body });
	await vi.waitFor(() => expect(document.body.textContent).toContain('with Shop'));
	expect(document.body.textContent).toContain('1 payment');
});
