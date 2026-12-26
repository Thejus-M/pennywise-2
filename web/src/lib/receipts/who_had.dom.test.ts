/* eslint-disable @typescript-eslint/no-explicit-any */
// Who had what shows on the bill: also what only I had, and always while the split is changed. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/'), params: {}, status: 200, state: {} } }));
import BillBoard from './BillBoard.svelte';
import BillPaper from './BillPaper.svelte';

const items = [{ line: 0, description: 'Rice', amount: 100 }, { line: 1, description: 'Soap', amount: 200 }];
const receipt = (o: any = {}) => ({ id: 'b', state: 'linked', readState: 'read', transactionId: 't', merchant: 'Demo Mart', date: '2026-12-02', total: 300, items, details: {}, fees: [], taxes: [], ...o });
const detail = { people: ['Asha'], overrides: {}, clubs: [], items: [{ line: 0, people: ['You'], mode: 'even', values: {} }, { line: 1, people: ['You', 'Asha'], mode: 'even', values: {} }] };
const txn = (split: any) => ({ id: 't', date: '2026-12-02', amount: -300, category: '', split });
const split = { paid: 300, myShare: 200, owed: 100, people: [{ person: 'Asha', share: 100, settled: false }], detail };
let c: any;
const show = (C: any, props: any) => { c = mount(C, { target: document.body, props }); flushSync(); };
const names = () => [...document.querySelectorAll('.who, .pills')].map((e) => [...e.querySelectorAll('i, button')].map((i) => (i.getAttribute('title') ?? i.getAttribute('aria-label'))!.split(/[ :]/)[0]));
beforeEach(() => { if (c) void unmount(c); c = null; document.body.innerHTML = ''; localStorage.clear(); });

test('an item that only I had carries my name on a split bill', () => {
	show(BillPaper, { receipt: receipt(), txn: txn(split) });
	expect(names()).toEqual([['You'], ['You', 'Asha']]);
});
test('also when only the picks on the bill say it', () => {
	show(BillPaper, { receipt: receipt({ state: 'unmatched', transactionId: null, assign: { 0: { people: [], me: true }, 1: { people: ['Asha'], me: false } } }), txn: null });
	expect(names()).toEqual([['You'], ['Asha']]);
});
test('one item of a bill that waits for its payment is split by percent', () => {
	const r = receipt({ state: 'unmatched', transactionId: null, assignPending: true, assign: { 0: { people: [], me: true }, 1: { people: ['Asha'], me: true, mode: 'percent', values: { You: 25, Asha: 75 } } } });
	show(BillBoard, { receipt: r, txn: null, startUnlocked: true });
	const amounts = () => document.querySelectorAll('.slip .item.row5')[2].querySelector('.under')!.textContent!.replace(/\s+/g, ' ');
	expect(amounts()).toContain('75/25%');
	(document.querySelectorAll('.slip .item.row5')[2] as HTMLElement).click();
	flushSync();
	const inputs = [...document.querySelectorAll<HTMLInputElement>('.vals input')];
	expect(inputs.map((i) => i.value)).toEqual(['25', '75']);
	// Parts that do not add up cannot be saved.
	inputs[1].value = '60';
	inputs[1].dispatchEvent(new Event('change', { bubbles: true }));
	flushSync();
	const save = [...document.querySelectorAll<HTMLButtonElement>('.savebar button')].at(-1)!;
	const got = [...document.querySelectorAll<HTMLInputElement>('.vals input')].map((i) => Number(i.value));
	expect(got.reduce((a, b) => a + b, 0) === 100 || save.disabled).toBe(true);
});
test('two of three pieces: a pill twice as wide, and the words on a tap', () => {
	localStorage.setItem('pw.billWords', '0');
	const one = [{ line: 1, description: 'Meals', qty: 3, amount: 708 }];
	show(BillPaper, { receipt: receipt({ state: 'unmatched', transactionId: null, items: one, total: 743, assign: { 1: { people: ['Asha'], me: true, mode: 'shares', values: { You: 1, Asha: 2 } } } }), txn: null, editable: true });
	const pills = [...document.querySelectorAll<HTMLButtonElement>('.pills button')];
	expect(pills.map((b) => b.style.width)).toEqual(['24px', '48px']);
	pills[1].click();
	flushSync();
	expect(document.querySelector('.told')!.textContent).toContain('2 of 3');
	expect(document.querySelector('.told')!.textContent).toContain('472');
	// The tap opens no value, and the split of the total follows the pieces.
	expect(document.querySelector('.item input')).toBeNull();
	expect([...document.querySelectorAll('.person .num')].map((e) => e.textContent)).toEqual(['₹247.67', '₹495.33']);
});
test('a bill that nobody shares names nobody', () => {
	show(BillPaper, { receipt: receipt({ assign: { 1: { people: ['Asha'], me: true } } }), txn: txn(null) });
	expect(names()).toEqual([]);
});
test('the split that is there shows while it is changed, also when the eye hides it on the bill', () => {
	localStorage.setItem('pw.billEye', '0');
	show(BillBoard, { receipt: receipt(), txn: txn(split), startUnlocked: true });
	expect(names()).toEqual([['You'], ['You', 'Asha']]);
	expect(document.querySelector('.eye-btn')).toBeNull();
	void unmount(c); document.body.innerHTML = '';
	show(BillBoard, { receipt: receipt(), txn: txn(split) });
	expect(names()).toEqual([]);
});
