// Several banks fetch together: the dock, its words, and the dialog that asks one bank at a time.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount, tick } from 'svelte';
import { store } from '#lib/store.svelte.ts';
import { roundTitle, rowLine, stepOf } from './fetch-words.ts';
import { askOf } from './ask.ts';
import FetchDock from './FetchDock.svelte';
import LoginDialog from './LoginDialog.svelte';

const f = (bank: string, stage: string, more: any = {}): any => ({ bank, job: 'j-' + bank, stage, message: 'Reading…', loggedIn: stage === 'running', screen: 0, warnings: [], ...more });
const otp = (n: number) => askOf({ asks: n, status: 'need_otp', need: { digits: 6 } });
const name = (x: any) => x.bank.toUpperCase();
const type = (el: HTMLInputElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
const settle = async () => { for (let i = 0; i < 6; i++) await tick(); flushSync(); };
const btn = (t: string) => [...document.querySelectorAll('button')].find((b) => b.getAttribute('aria-label') === t || b.textContent?.trim() === t) as HTMLButtonElement;

beforeEach(() => {
	document.body.innerHTML = '';
	store.banks = ['sbi', 'axis', 'hdfc'].map((id) => ({ id, label: id.toUpperCase(), txdb: id.toUpperCase(), configured: true, installed: true }));
	store.fetches = []; store.dockOpen = true; store.dockShut = ''; store.offline = false; store.wide = false;
});

test('the words of a round', () => {
	expect(roundTitle([f('sbi', 'otp-needed', { ask: otp(1) }), f('hdfc', 'running')], name)).toEqual({ head: 'SBI needs you', sub: 'Needs the code from your SMS' });
	expect(roundTitle([f('sbi', 'done', { result: { added: 2 } }), f('hdfc', 'running'), f('axis', 'waiting')], name)).toEqual({ head: 'Fetching HDFC', sub: '1 of 3 banks done' });
	expect(roundTitle([f('sbi', 'done', { result: { added: 2 } }), f('hdfc', 'error')], name)).toEqual({ head: '2 new payments', sub: 'HDFC did not finish' });
	expect(rowLine(f('sbi', 'done', { result: { added: 0, matched: 5, held: 1 } }))).toBe('Nothing new · 5 saved before · 1 to look at');
	expect([f('a', 'waiting'), f('a', 'running'), f('a', 'saving'), f('a', 'done')].map(stepOf)).toEqual([0, 1, 2, 3]);
});
test('a row for each bank; Stop ends one bank, Stop all ends all; Close hides only this round', async () => {
	const stop = vi.spyOn(store, 'cancelFetch').mockResolvedValue();
	store.fetches = [f('sbi', 'running'), f('axis', 'waiting')];
	mount(FetchDock, { target: document.body }); flushSync();
	expect(document.querySelectorAll('.dock li').length).toBe(2);
	expect(document.querySelector('.dock .x')).toBeNull(); // it cannot be closed while it runs
	btn('Stop AXIS').click();
	btn('Stop all').click();
	expect(stop.mock.calls).toEqual([['axis'], []]);
	store.fetches = [f('sbi', 'error', { message: 'The page changed.' }), f('axis', 'done', { result: { added: 1 } })]; await settle();
	expect(document.querySelector('.dock')!.textContent).toContain('The page changed.');
	btn('Close').click(); flushSync();
	expect(store.dockShut).toBe('j-sbi,j-axis');
	stop.mockRestore();
});
test('a second bank that asks waits: the half-typed answer of the first one stays and goes to the first one', async () => {
	const sent: any[] = [];
	store.answerBank = async (v: string, to: any) => (sent.push([v, to]), '');
	const text = (n: number) => askOf({ asks: n, status: 'need_input', need: { kind: 'captcha', png_b64: 'AA' } });
	store.fetches = [f('sbi', 'otp-needed', { ask: text(1) })];
	mount(LoginDialog, { target: document.body }); await settle();
	const el = document.querySelector('dialog input') as HTMLInputElement;
	type(el, 'aB3');
	store.fetches = [f('axis', 'otp-needed', { ask: otp(1) }), f('sbi', 'otp-needed', { ask: text(1) })]; await settle();
	expect((document.querySelector('dialog input') as HTMLInputElement).value).toBe('aB3');
	expect(document.querySelector('#login-title')!.textContent).toBe('Type the letters in the picture');
	document.querySelector('dialog form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); await settle();
	expect(sent).toEqual([['aB3', { job: 'j-sbi', asks: 1 }]]);
	// SBI goes on: now Axis is asked.
	store.fetches = [f('axis', 'otp-needed', { ask: otp(1) }), f('sbi', 'running', { message: 'Reading the savings account' })]; await settle();
	expect(document.querySelector('#login-title')!.textContent).toBe('Type the code from AXIS');
});
test('two banks ask at once: a tap on a name goes to that bank, and the answer too', async () => {
	const sent: any[] = [];
	store.answerBank = async (v: string, to: any) => (sent.push([v, to]), '');
	const text = (n: number) => askOf({ asks: n, status: 'need_input', need: { kind: 'captcha', png_b64: 'AA' } });
	store.fetches = [f('sbi', 'qr-ready', { qr: 'data:,x' }), f('axis', 'otp-needed', { ask: text(1) })];
	mount(LoginDialog, { target: document.body }); await settle();
	expect(document.querySelector('#login-title')!.textContent).toBe('Scan with the SBI app');
	([...document.querySelectorAll('dialog .who button')].find((b) => /AXIS/.test(b.textContent ?? '')) as HTMLButtonElement).click(); await settle();
	const el = document.querySelector('dialog input') as HTMLInputElement;
	type(el, 'xY9'); flushSync();
	document.querySelector('dialog form')!.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); await settle();
	expect(sent).toEqual([['xY9', { job: 'j-axis', asks: 1 }]]);
});
test('"Stop SBI?" never becomes "Stop AXIS?" under the finger', async () => {
	const stop = vi.spyOn(store, 'cancelFetch').mockResolvedValue();
	store.fetches = [f('sbi', 'otp-needed', { ask: otp(1) }), f('axis', 'otp-needed', { ask: otp(1) })];
	mount(LoginDialog, { target: document.body }); await settle();
	btn('Stop the fetch').click(); await settle();
	expect(document.querySelector('dialog')!.textContent).toContain('Stop SBI? Nothing of it is saved');
	store.fetches = [f('sbi', 'running', { message: 'Stopping…' }), f('axis', 'otp-needed', { ask: otp(1) })]; await settle();
	expect(document.querySelector('#login-title')!.textContent).toBe('Type the code from AXIS');
	expect(document.querySelector('dialog')!.textContent).not.toContain('Nothing of it is saved');
	expect(document.querySelectorAll('dialog input').length).toBe(6);
	stop.mockRestore();
});
test('no Stop while a bank is being saved: it would do nothing', () => {
	store.fetches = [f('sbi', 'saving')];
	mount(FetchDock, { target: document.body }); flushSync();
	expect(btn('Stop SBI')).toBeUndefined();
});
test('the full screen shows every bank at once with its page; one page alone on a tap; Escape goes back', async () => {
	store.fetches = [f('sbi', 'running', { screen: 3 }), f('hdfc', 'running', { screen: 5 }), f('axis', 'waiting')];
	mount(FetchDock, { target: document.body }); flushSync();
	const pages = () => document.querySelectorAll('.dock .live img').length;
	expect(pages()).toBe(0);
	btn('Show the fetch on the full screen').click(); await settle();
	expect([pages(), document.querySelectorAll('.dock li').length]).toEqual([2, 3]);
	btn('Show only SBI').click(); await settle();
	expect(document.querySelectorAll('.dock li').length).toBe(1);
	const esc = () => { window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true })); flushSync(); };
	esc();
	expect(document.querySelectorAll('.dock li').length).toBe(3);
	esc();
	expect(document.querySelector('.dock.full')).toBeNull();
	expect(btn('Stop SBI')).toBeDefined();
});
