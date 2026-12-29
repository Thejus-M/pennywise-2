// "Why no rule?" in an open payment. Made-up data only.
import { expect, test, vi } from 'vitest';
import { flushSync, mount } from 'svelte';
import { setTransport } from '#lib/p2/client.ts';
import WhyNoRule from './WhyNoRule.svelte';

const put = (near: any[]) => {
	document.body.innerHTML = '';
	setTransport(async () => new Response(JSON.stringify({ near }), { status: 200 }));
	mount(WhyNoRule, { target: document.body, props: { t: { id: 'a' } } });
};
test('the rule that nearly fits and its reason show on a tap', async () => {
	put([{ rule_id: 'r', name: 'Settle', miss: 'note' }]);
	await vi.waitFor(() => expect(document.querySelector('button')?.textContent).toContain('Why no rule?'));
	expect(document.body.textContent).not.toContain('Settle');
	document.querySelector('button')!.click(); flushSync();
	expect(document.body.textContent).toContain('Settle is for payments with no note.');
});
test('with no rule near there is nothing', async () => {
	put([]);
	await new Promise((r) => setTimeout(r, 20));
	expect(document.body.textContent).toBe('');
});
