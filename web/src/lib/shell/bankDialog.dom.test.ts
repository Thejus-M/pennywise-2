import { afterEach, expect, test } from 'vitest';
import { mount, flushSync, unmount, tick } from 'svelte';
import LoginDialog from '#lib/shell/LoginDialog.svelte';
import CodeBoxes from '#lib/ui/CodeBoxes.svelte';
import { store } from '#lib/store.svelte.ts';
import { askOf } from '#lib/shell/ask.ts';

let c: any;
afterEach(() => { if (c) c = null; document.body.innerHTML = ''; });
const say = (job: any, msg = 'step') => {
	store.fetches = [{ bank: 'b1', job: 'j1', loggedIn: false, screen: 0, stage: job ? 'otp-needed' : 'running', message: msg, ask: job ? askOf(job) : undefined, updated: String(Math.random()) }];
	flushSync();
};
const type = (el: HTMLInputElement, v: string) => { el.value = v; el.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };

test('a half-typed captcha stays when the next poll says the same', () => {
	store.banks = [{ id: 'b1', label: 'SBI', txdb: 'SBI' }];
	const job = { asks: 1, status: 'need_input', need: { kind: 'captcha', png_b64: 'AA' } };
	say(job);
	c = mount(LoginDialog, { target: document.body }); flushSync();
	const el = document.querySelector('dialog input') as HTMLInputElement;
	type(el, 'aB3');
	expect(el.value).toBe('aB3');
	say(job); // the poll 1.5 s later: only `updated` differs
	const v = el.value;
	expect(v).toBe('aB3');
});
test('a failed send keeps its message', async () => {
	let calls = 0;
	store.answerBank = async () => (calls++, 'no connection');
	const job = { asks: 1, status: 'need_otp', need: { digits: 6 } };
	say(job);
	c = mount(LoginDialog, { target: document.body }); flushSync(); await tick();
	const el = document.querySelector('dialog input') as HTMLInputElement;
	type(el, '123456'); await new Promise((r) => setTimeout(r)); flushSync();
	expect(calls).toBe(1);
	expect(document.querySelector('.state')!.textContent).toContain('no connection');
	say(job);
	const t = document.querySelector('.state')!.textContent;
	expect(t).toContain('no connection');
});
test('typing a new code over a full one sends only the new code', async () => {
	const sent: string[] = [];
	c = mount(CodeBoxes, { target: document.body, props: { length: 6, label: 'x', onfull: (s: string) => sent.push(s) } }); flushSync(); await tick();
	const b = [...document.querySelectorAll('.boxes input')] as HTMLInputElement[];
	type(b[0], '111111');
	'234567'.split('').forEach((d, i) => type(b[i], d));
	expect(sent).toEqual(['111111', '234567']);
});
test('a resend is no wrong code', async () => {
	const job = (n: number, m: string) => ({ asks: n, status: 'need_otp', progress: [m], need: { digits: 6 } });
	say(job(2, 'A new code was requested. Enter it when it arrives.'));
	c = mount(LoginDialog, { target: document.body }); flushSync();
	const bad = !!document.querySelector('.boxes.bad');
	expect(bad).toBe(false);
});
test('digits typed for one bank are there again after a look at the other one', async () => {
	store.banks = [{ id: 'b1', label: 'SBI', txdb: 'SBI' }, { id: 'b2', label: 'Axis', txdb: 'AXIS' }];
	const job = (n: number) => ({ asks: n, status: 'need_input', need: { kind: 'text', label: 'Answer' } });
	const both = (n: number) => {
		store.fetches = ['b1', 'b2'].map((bank) => ({ bank, job: 'j' + bank, loggedIn: false, screen: 0, stage: 'otp-needed', message: '', ask: askOf(job(bank === 'b1' ? n : 1) as any), updated: String(Math.random()) }));
		flushSync();
	};
	both(1);
	c = mount(LoginDialog, { target: document.body }); flushSync(); await tick();
	const input = () => document.querySelector('dialog input:not([type=radio])') as HTMLInputElement;
	const tab = (name: string) => { const b = [...document.querySelectorAll('.who button, .who label, .who input')].find((x) => (x.textContent || (x as any).ariaLabel || '').includes(name)) as HTMLElement; b.click(); flushSync(); };
	type(input(), '12');
	tab('Axis');
	expect(input().value).toBe('');
	tab('SBI');
	expect(input().value).toBe('12');
	tab('Axis'); both(2); tab('SBI');
	expect(input().value, 'a new code has other digits').toBe('');
});
test('a code that was copied while two banks ask waits for a tap, and goes to the bank in front', async () => {
	store.banks = [{ id: 'b1', label: 'SBI', txdb: 'SBI' }];
	const sent: string[] = [];
	store.answerBank = async (v: string) => (sent.push(v), '');
	say({ asks: 1, status: 'need_otp', need: { digits: 6, clipboard: true, copied: '42' } });
	c = mount(LoginDialog, { target: document.body }); flushSync(); await tick();
	const b = [...document.querySelectorAll('dialog button')].find((x) => x.textContent!.includes('••42 for SBI')) as HTMLElement;
	b.click(); await tick();
	expect(sent).toEqual(['copied']);
});
test('the clipboard of this device: a code goes out after a tap, a text without one does not', async () => {
	let text = 'no code here';
	Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { readText: async () => text } });
	const sent: string[] = [];
	store.answerBank = async (v: string) => (sent.push(v), '');
	say({ asks: 1, status: 'need_otp', need: { digits: 6 } });
	c = mount(LoginDialog, { target: document.body }); flushSync(); await tick();
	const tap = async () => { ([...document.querySelectorAll('dialog button')].find((x) => x.textContent!.includes('Paste the code')) as HTMLElement).click(); await new Promise((r) => setTimeout(r)); flushSync(); };
	await tap();
	expect([sent, document.querySelector('.state')!.textContent!.trim()]).toEqual([[], 'There is no code of 6 digits in the clipboard.']);
	text = 'Your OTP is 654321.';
	await tap();
	expect(sent).toEqual(['654321']);
});
