import { expect, test, vi, beforeEach } from 'vitest';
import { mount, flushSync } from 'svelte';
import { store } from '#lib/store.svelte.ts';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/split/zz'), params: { id: 'x' }, status: 200, state: {} } }));
import Bills from '../../routes/bills/+page.svelte';
import Split from '../../routes/split/[id]/+page.svelte';
import CodeBoxes from '#lib/ui/CodeBoxes.svelte';
beforeEach(() => { document.body.innerHTML = ''; });
const snap = (o: any) => ({ transactions: [], trips: [], receipts: [], recurring: [], cards: [], failed: [], ...o });
test('D1 cards did not load: Bills must not say All paid', () => {
	store.snap = snap({ failed: ['cards'] });
	mount(Bills, { target: document.body }); flushSync();
	expect(document.body.textContent).not.toContain('All paid');
});
test('D2 split page opened by its link on a phone has a way out', () => {
	store.wide = false; store.navigated = false;
	store.snap = snap({ transactions: [{ id: 'x', date: '2026-12-01', amount: -10, name: 'A', merchant: 'A SHOP', account: '1234', category: '', subcategory: '' }] });
	mount(Split, { target: document.body, props: { params: { id: 'x' }, data: {} } as any }); flushSync();
	const back = document.querySelector('[aria-label^="Back"]');
	expect(back).toBeTruthy();
	expect(back!.tagName).toBe('A');
});
test('D2b split page of an unknown payment on a phone has a way out', () => {
	store.wide = false; store.snap = snap({});
	mount(Split, { target: document.body, props: { params: { id: 'x' }, data: {} } as any }); flushSync();
	expect(document.querySelectorAll('main a, main button').length).toBeGreaterThan(0);
});
test('D3 one wrong digit corrected before the code is full still sends', async () => {
	const sent: string[] = [];
	mount(CodeBoxes, { target: document.body, props: { length: 6, label: 'x', onfull: (s: string) => sent.push(s) } }); flushSync();
	const b = [...document.querySelectorAll('.boxes input')] as HTMLInputElement[];
	const t = (i: number, v: string) => { b[i].value = v; b[i].dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
	'12345'.split('').forEach((d, i) => t(i, d)); t(2, ''); t(2, '9'); t(5, '6');
	expect(sent).toEqual(['129456']);
});
