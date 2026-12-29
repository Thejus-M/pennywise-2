// The "New" tag: on what a fetch added in the last half hour, and gone by itself. Made-up data.
import 'fake-indexeddb/auto';
import { flushSync, mount } from 'svelte';
import { expect, test, vi } from 'vitest';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn() }));
vi.mock('$app/env', () => ({ version: 'v1' }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/'), params: {}, status: 200, state: {} } }));

const row = (id: string, extra: object = {}) => ({ id, date: '2026-12-10', amount: -100, merchant: 'DEMO SHOP', counterparty: 'Demo shop', bank: 'SBI', accountType: 'checking', last4: '1234', status: 'settled', category: 'Food', subcategory: '', tracked: true, ...extra });

test('a payment and a transfer say New for half an hour after the fetch', async () => {
	const { store } = await import('#lib/store.svelte.ts');
	const { default: TxnRow } = await import('./TxnRow.svelte');
	const { default: TransferRow } = await import('./TransferRow.svelte');
	const at = store.now - 60_000;
	const show = (C: any, props: object) => {
		const el = document.body.appendChild(document.createElement('div'));
		mount(C, { target: el, props: props as any });
		flushSync();
		return () => /\bNew\b/.test(el.textContent ?? '');
	};
	const added = show(TxnRow, { t: row('a', { addedAt: at }) });
	const known = show(TxnRow, { t: row('b') });
	const out = row('c'), into = row('d', { amount: 100, last4: '5678', addedAt: at });
	const moved = show(TransferRow, { x: { isTransfer: true, id: 'c>d', out, in: into, matchedBy: 'ref', certainty: 1, isNew: false } });
	expect([added(), known(), moved()]).toEqual([true, false, true]);
	store.now = at + 30 * 60_000;
	flushSync();
	expect([added(), known(), moved()]).toEqual([false, false, false]);
});
