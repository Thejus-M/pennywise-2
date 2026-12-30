// Cases a bug hunt proved wrong once: the people list, joined names, the board of a bill. Made-up data only.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeEach, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
import { store } from '#lib/store.svelte.ts';
import PeoplePicker from './PeoplePicker.svelte';
import BillBoard from '../receipts/BillBoard.svelte';
vi.stubGlobal('matchMedia', (q: string) => ({ matches: false, media: q, addEventListener() {}, removeEventListener() {} }));
const asha = { id: 'p1', name: 'Asha', also: ['Asha Kumar'], count: 3, lastDate: '2026-12-01', owes: 0, parts: [] };
let c: any;
beforeEach(() => { if (c) void unmount(c); c = null; document.body.innerHTML = ''; });
const snap = (o: any = {}) => (store.snap = { transactions: [], groups: [], failed: [], contacts: [], people: [asha], receipts: [], recurring: [], cards: [], trips: [], ...o } as any);
const type = (v: string) => { const i = document.querySelector('input[type=search]') as HTMLInputElement; i.value = v; i.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); return i; };
const names = () => [...document.querySelectorAll('.pname')].map((x) => x.textContent);

it('another name of a person finds the person, and is not a new name', () => {
	snap(); c = mount(PeoplePicker, { target: document.body, props: { on: [], ontoggle: () => {} } }); flushSync();
	type('Asha Kumar');
	expect({ rows: names(), add: document.querySelector('.new')?.textContent ?? null }).toEqual({ rows: ['Asha'], add: null });
});
it('Enter on a typed name with another name of a picked person does not give two of them', () => {
	snap(); const got: string[] = [];
	c = mount(PeoplePicker, { target: document.body, props: { on: ['Asha'], ontoggle: (n: string) => got.push(n) } }); flushSync();
	type('Asha Kumar').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); flushSync();
	expect(got).not.toContain('Asha Kumar');
});
it('two spaces in a typed name still find the person', () => {
	snap({ people: [{ ...asha, name: 'Asha K', also: [] }] }); c = mount(PeoplePicker, { target: document.body, props: { on: [], ontoggle: () => {} } }); flushSync();
	type('Asha  K');
	expect({ rows: names(), add: document.querySelector('.new')?.textContent ?? null }).toEqual({ rows: ['Asha K'], add: null });
});
it('Enter on part of a name of a person already in does not take them off', () => {
	snap({ people: [asha, { ...asha, id: 'p2', name: 'Aadesh', also: [], count: 1 }] }); const got: string[] = [];
	c = mount(PeoplePicker, { target: document.body, props: { on: ['Asha'], ontoggle: (n: string) => got.push(n) } }); flushSync();
	type('ash').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); flushSync();
	expect(got).not.toContain('Asha');
});
const bill = (people: string[]) => ({ id: 'r', state: 'unmatched', total: 300, assign: { 1: { people, me: true }, 2: { people: [], me: true } }, items: [{ line: 1, description: 'Tea', amount: 100 }, { line: 2, description: 'Rice', amount: 200 }] });
const btn = (t: string) => [...document.querySelectorAll('button')].find((b) => b.textContent?.trim() === t) as HTMLButtonElement;
it('a name in other letters on a waiting bill is the same person in the list', () => {
	snap(); const w = vi.spyOn(store, 'assignReceipt').mockResolvedValue(undefined as any);
	c = mount(BillBoard, { target: document.body, props: { receipt: bill(['ASHA']), startUnlocked: true } }); flushSync();
	btn('+ Add').click(); flushSync();
	const checked = [...document.querySelectorAll('.prow')].map((r) => [r.querySelector('.pname')?.textContent, (r.querySelector('input') as HTMLInputElement | null)?.checked]);
	expect(checked).toEqual([['Asha', true]]);
});
import * as S from '../split/state.ts';
import { join, start } from '../split/test_help.ts';

import ItemSplit from '../receipts/ItemSplit.svelte';
const chips = () => [...document.querySelectorAll('button')].map((b) => b.textContent?.trim() ?? '');
it('a new name that is typed before Done is on the bill (the field before 69f7c20 kept it)', () => {
	snap({ people: [] }); c = mount(BillBoard, { target: document.body, props: { receipt: bill([]), startUnlocked: true } }); flushSync();
	btn('+ Add').click(); flushSync(); type('Meera');
	btn('Done').click(); flushSync();
	expect(chips().some((x) => x.includes('Meera'))).toBe(true);
});
it('the full name of a person on the bill and Enter keeps them on their items (as before 69f7c20)', () => {
	snap(); c = mount(BillBoard, { target: document.body, props: { receipt: bill(['Asha']), startUnlocked: true } }); flushSync();
	const on = () => chips().filter((x) => x.includes('Asha')).length;
	expect(on()).toBeGreaterThan(0);
	btn('+ Add').click(); flushSync();
	type('Asha').dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); flushSync();
	expect(on()).toBeGreaterThan(0);
});
it('ItemSplit: a new name that is typed before Done is on the item', () => {
	snap({ people: [] }); const l = [{ line: 1, description: 'Tea', amount: 100 }] as any;
	c = mount(ItemSplit, { target: document.body, props: { draft: start(null, l), rowKey: 1, amount: 100, title: 'Tea' } }); flushSync();
	btn('+ Add').click(); flushSync(); type('Meera');
	btn('Done').click(); flushSync();
	expect(chips().some((x) => x.includes('Meera'))).toBe(true);
});
