// Small ways out: Esc, Back and Undo. Made-up data only.
import { expect, test, vi, beforeEach } from 'vitest';
import { mount, flushSync } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/trips/t1?tab=payments'), params: { id: 't1' }, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import Trip from '../../routes/trips/[id]/+page.svelte';
import RowPanel from '#lib/sections/RowPanel.svelte';
const snap = (o: any) => ({ transactions: [], trips: [], receipts: [], recurring: [], cards: [], failed: [], ...o });
const pay = { id: 'x', date: '2026-12-02', amount: -10, name: 'A', merchant: 'A SHOP', account: '1234', category: 'Food', subcategory: '', tripId: 't1' };
const trip = { id: 't1', name: 'Goa', start: '2026-12-01', end: '2026-12-05', status: 'done', total: 10, byCategory: [], leftOut: [], friends: 0 };
const by = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === t) as HTMLButtonElement;
beforeEach(() => { document.body.innerHTML = ''; store.wide = false; store.navigated = false; store.snap = snap({ transactions: [pay], trips: [trip] }); });
test('Esc leaves the select mode of a trip', () => {
	mount(Trip, { target: document.body, props: { params: { id: 't1' }, data: {} } as any }); flushSync();
	by('Select').click(); flushSync();
	expect(by('Cancel')).toBeTruthy();
	document.body.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); flushSync();
	expect(by('Select')).toBeTruthy();
});
test('a copy that was removed can come back', async () => {
	const w = vi.spyOn(store, 'write').mockResolvedValue({ cmd: 'c1' });
	store.snap = snap({ transactions: [{ ...pay, dupeOf: 'y' }, { ...pay, id: 'y' }] });
	mount(RowPanel, { target: document.body, props: { t: store.transactions[0] } as any }); flushSync();
	by('Hide this copy').click();
	await Promise.resolve(); await Promise.resolve();
	expect(w.mock.calls[0][0]).toEqual(['dupe-remove', 'x']);
	const t: any = store.toasts.at(-1);
	t.undo();
	expect(w.mock.calls.at(-1)![0]).toEqual(['undo', 'c1']);
	w.mockRestore();
});
test('a copy that Pennywise did not see can be paired by hand', async () => {
	const w = vi.spyOn(store, 'write').mockResolvedValue({ cmd: 'c1' });
	const one = { ...pay, accountId: 'a1' };
	store.snap = snap({ transactions: [one, { ...one, id: 'far', date: '2026-12-20' }, { ...one, id: 'y', date: '2026-12-03', merchant: 'SHOP A' }] });
	mount(RowPanel, { target: document.body, props: { t: store.transactions[0] } as any }); flushSync();
	expect(by('Hide this copy')).toBeUndefined();
	const all = () => [...document.querySelectorAll('button,[role=menuitem]')] as HTMLElement[];
	all().find((b) => /^More/.test(b.textContent?.trim() ?? ''))?.click(); flushSync();
	(document.querySelector('[aria-label="More actions"]') as HTMLElement).click(); flushSync();
	all().find((b) => b.textContent?.includes('Saved twice: hide this one'))!.click();
	await new Promise((r) => setTimeout(r)); flushSync();
	by('Hide this copy').click();
	expect(w.mock.calls[0][0]).toEqual(['dupe-remove', 'x', 'y']);
	w.mockRestore();
});
test('one change comes while a write hangs: it is asked for after 20 s', async () => {
	vi.useFakeTimers();
	const once = vi.spyOn(store as any, 'refreshOnce').mockResolvedValue(undefined);
	const { api } = await import('#lib/api.ts');
	vi.spyOn(api, 'post').mockReturnValue(new Promise(() => {}) as any);
	store.offline = false;
	void store.write(['x']);
	vi.advanceTimersByTime(1000);
	void store.refresh(); // the event of another device
	await vi.advanceTimersByTimeAsync(180_000);
	vi.useRealTimers();
	expect(once.mock.calls.length).toBeGreaterThan(0);
});
