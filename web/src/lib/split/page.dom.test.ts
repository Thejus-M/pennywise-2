// The split page: Save waits, says why it is off, and nothing typed gets lost. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount } from 'svelte';
const nav = vi.hoisted(() => ({ before: [] as any[], goto: vi.fn() }));
vi.mock('$app/navigation', () => ({ goto: nav.goto, beforeNavigate: (f: any) => nav.before.push(f), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/split/a'), params: { id: 'a' }, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import Split from '../../routes/split/[id]/+page.svelte';
const btn = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === t) as HTMLButtonElement;
const leaves = (willUnload = false) => { const cancel = vi.fn(); nav.before.at(-1)({ willUnload, cancel }); return !cancel.mock.calls.length; };
const start = (o: any = {}) => {
	store.snap = { transactions: [{ id: 'a', date: '2026-12-02', amount: -300, merchant: 'Shop', counterparty: 'Shop', groupKey: 'payee:Shop', category: '', ...o }], trips: [], receipts: [], recurring: [], cards: [], failed: [], people: [], groups: [] } as any;
	mount(Split, { target: document.body }); flushSync();
};
const add = (n: string) => {
	(document.querySelector('[aria-label="Add or remove people"]') as HTMLElement).click(); flushSync();
	const f = document.querySelector('[aria-label="Search people"]') as HTMLInputElement;
	f.value = n; f.dispatchEvent(new Event('input', { bubbles: true })); flushSync();
	f.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); flushSync();
	btn('Done').click(); flushSync();
};
let w: any;
beforeEach(() => { document.body.innerHTML = ''; nav.before.length = 0; nav.goto.mockClear(); store.wide = true; store.offline = false; store.navigated = false; store.toasts = []; w = vi.spyOn(store, 'write').mockResolvedValue({ cmd: 'c1' }); w.mockClear(); });

test('a new name is saved with the split only, and Save tells what is owed, with Undo', async () => {
	start();
	expect([leaves(), btn('Save split').disabled]).toEqual([true, true]);
	add('Asha');
	expect(w).not.toHaveBeenCalled();
	expect([leaves(), leaves()]).toEqual([false, true]);
	btn('Save split').click();
	await vi.waitFor(() => expect(nav.goto).toHaveBeenCalledWith('/transactions'));
	expect(w.mock.calls[0][0].slice(0, 3)).toEqual(['txn-split', 'a', 'Asha=150']);
	expect(store.toasts.at(-1)!.text).toBe('Split saved. Asha owes ₹150.00.');
	expect(store.toasts.at(-1)!.undo).toBeTruthy();
	expect(leaves()).toBe(true);
});
test('not saved: the page stays with the draft', async () => {
	start(); add('Asha');
	w.mockResolvedValueOnce(null);
	btn('Save split').click();
	await vi.waitFor(() => expect(btn('Save split')?.disabled).toBe(false));
	expect(nav.goto).not.toHaveBeenCalled();
	expect(leaves()).toBe(false);
});
test('with no server, Save is off and says it', () => {
	start(); add('Asha'); store.offline = true; flushSync();
	expect(btn('Save split').disabled).toBe(true);
	expect(document.querySelector('.why')!.textContent).toContain('Your changes stay on this page');
});
