/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeEach, expect, it, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { store } from '#lib/store.svelte.ts';
import PeoplePicker from './PeoplePicker.svelte';

vi.stubGlobal('matchMedia', (q: string) => ({ matches: false, media: q, addEventListener() {}, removeEventListener() {} }));

const base = { transactions: [], groups: [], failed: [] };
let host: HTMLElement;
beforeEach(() => {
	document.body.innerHTML = '';
	host = document.body.appendChild(document.createElement('div'));
});
function show(snap: any, on: string[] = []) {
	store.snap = { ...base, people: [], contacts: [], ...snap } as any;
	const got: string[] = [];
	const c = mount(PeoplePicker, { target: host, props: { on, ontoggle: (n: string) => got.push(n) } });
	flushSync();
	const text = () => [...host.querySelectorAll('.pname')].map((x) => x.textContent);
	const type = (v: string) => { const i = host.querySelector('input[type=search]') as HTMLInputElement; i.value = v; i.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
	return { got, text, type, close: () => unmount(c) };
}
const people = Array.from({ length: 40 }, (_, i) => ({ name: `Friend ${i}`, count: i, lastDate: '' }));
const contacts = Array.from({ length: 20 }, (_, i) => ({ name: `Payee ${i}`, count: 20 - i, lastDate: '2026-12-01' }));

it('shows everyone I split with, and then the persons I paid', () => {
	const p = show({ people, contacts });
	expect(p.text().length).toBe(40 + 12);
	expect(p.text()[0]).toBe('Friend 39');
	expect(host.textContent).toContain('From your payments');
	([...host.querySelectorAll('button')].find((b) => b.textContent?.includes('Show all 20')) as HTMLElement).click();
	flushSync();
	expect(p.text().length).toBe(60);
	p.close();
});

it('finds a paid person, and offers to add only a name nobody has', () => {
	const p = show({ people, contacts });
	p.type('payee 19');
	expect(p.text()).toEqual(['Payee 19']);
	expect(host.querySelector('.new')).toBeNull();
	(host.querySelector('.prow input') as HTMLElement).click();
	p.type('  New   Name ');
	(host.querySelector('.new') as HTMLElement).click();
	expect(p.got).toEqual(['Payee 19', 'New Name']);
	p.close();
});

it('on a phone the keyboard does not open by itself; a failed load is not an empty list', () => {
	const p = show({ failed: ['people'] });
	expect(host.querySelector('input[type=search]')!.hasAttribute('data-late')).toBe(true);
	expect(host.querySelector('[role=alert]')!.textContent).toContain('did not load');
	p.close();
});

it('a group puts in everyone who is not in yet, and a second tap takes them out', () => {
	const groups = [{ name: 'Flat', members: ['Friend 1', 'You', 'Friend 2'] }];
	const chip = () => host.querySelector('.group') as HTMLElement;
	let p = show({ people, contacts, groups }, ['Friend 1']);
	expect(chip().textContent).toContain('2');
	chip().click();
	expect(p.got).toEqual(['Friend 2']);
	p.close();
	p = show({ people, contacts, groups }, ['FRIEND 1', 'Friend 2']);
	expect(chip().getAttribute('aria-pressed')).toBe('true');
	// They are a group already: nothing to save.
	expect(host.textContent).not.toContain('as a group');
	chip().click();
	expect(p.got).toEqual(['FRIEND 1', 'Friend 2']);
	p.close();
});

it('saves the people picked now as a group, and asks before it deletes one', () => {
	const save = vi.spyOn(store, 'saveGroup').mockImplementation(() => {});
	const drop = vi.spyOn(store, 'deleteGroup').mockImplementation(() => {});
	const p = show({ people, contacts, groups: [{ name: 'Flat', members: ['Friend 9'] }] }, ['Friend 1', 'Friend 2']);
	const tap = (t: string) => { ([...host.querySelectorAll('button')].find((b) => b.textContent?.includes(t)) as HTMLElement).click(); flushSync(); };
	tap('Save these 2 as a group');
	const i = host.querySelector('.naming input') as HTMLInputElement;
	i.value = 'Office'; i.dispatchEvent(new Event('input', { bubbles: true })); flushSync();
	(host.querySelector('.naming button') as HTMLElement).click(); flushSync();
	expect(save).toHaveBeenCalledWith('Office', ['Friend 1', 'Friend 2']);
	// A tap only says so; the second click of a screen reader, or a hold, does it.
	tap('Edit'); tap('Flat');
	expect(drop).not.toHaveBeenCalled();
	tap('Hold to delete Flat');
	expect(drop).toHaveBeenCalledWith('Flat');
	p.close();
});
