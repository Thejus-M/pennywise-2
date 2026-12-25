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
const names = () => [...document.querySelectorAll('.who')].map((e) => [...e.querySelectorAll('i')].map((i) => i.getAttribute('title')!.split(' ')[0]));
beforeEach(() => { if (c) void unmount(c); c = null; document.body.innerHTML = ''; localStorage.clear(); });

test('an item that only I had carries my name on a split bill', () => {
	show(BillPaper, { receipt: receipt(), txn: txn(split) });
	expect(names()).toEqual([['You'], ['You', 'Asha']]);
});
test('also when only the picks on the bill say it', () => {
	show(BillPaper, { receipt: receipt({ state: 'unmatched', transactionId: null, assign: { 0: { people: [], me: true }, 1: { people: ['Asha'], me: false } } }), txn: null });
	expect(names()).toEqual([['You'], ['Asha']]);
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
