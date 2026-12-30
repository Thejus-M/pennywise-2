// A UPI screen has no items: its whole amount is split, before and after the payment comes. Made-up data only.
/* eslint-disable */
import 'fake-indexeddb/auto';
import { expect, test, vi } from 'vitest';
import { flushSync, mount, tick } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
const P = vi.hoisted(() => ({ page: { url: new URL('http://x/'), params: { id: 'u' } as any, status: 200, state: {} } }));
vi.mock('$app/state', () => P);
import { store } from '#lib/store.svelte.ts';
import Page from '../../routes/split/photo/[id]/+page.svelte';

test('a UPI screen that waits: its split shows, changes and is saved as a whole', async () => {
	store.offline = false;
	vi.spyOn(store, 'receipts', 'get').mockReturnValue([{ id: 'u', kind: 'upi', merchant: 'Demo Tea', date: '2026-12-02', total: 300, scanning: false, items: [], taxes: [], assignWhole: { mode: 'equal', people: ['Asha', 'Ravi'], values: {} } }] as any);
	const save = vi.spyOn(store, 'assignReceipt').mockResolvedValue(true as any);
	mount(Page, { target: document.body }); flushSync();
	expect(document.body.textContent).toContain('\u20b9100');
	expect(document.body.textContent).not.toContain('Who had what?');
	[...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Save split')!.click();
	await tick();
	expect(save).toHaveBeenCalledWith('u', [], { mode: 'equal', values: {}, people: ['Asha', 'Ravi'] });
});
