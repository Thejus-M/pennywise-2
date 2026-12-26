// The dots on a transfer: a card bill has two at most, and a tap says what they mean.
import { flushSync, mount, unmount } from 'svelte';
import { expect, test } from 'vitest';
import TransferRow from '#lib/sections/TransferRow.svelte';
import { M, store } from '#lib/store.svelte.ts';
import { HINT_DOTS, TIPS, tipAt, wasSeen } from '#lib/tips.svelte.ts';

test('a tap on the dots explains them, and does not press the row', () => {
	localStorage.clear();
	const t = { id: 't1', date: '2026-12-05', amount: -100, currency: 'INR', merchant: 'CARD BILL', bank: 'SBI', accountType: 'savings', last4: '1111', balance: 5, transferSelf: true, transferCard: true, transferOther: 'HDFC', transferTo: '2222' };
	const app = mount(TransferRow, { target: document.body, props: { x: M.collapseTransfers([t], [], [t])[0] } });
	flushSync();
	const dots = document.querySelector<HTMLButtonElement>('button.pips')!;
	expect(dots.querySelectorAll('i').length).toBe(2);
	expect(dots.querySelectorAll('i.on').length).toBe(2);
	dots.click();
	flushSync();
	expect(store.openId, 'the row stays closed').toBeFalsy();
	expect(document.querySelector('[role=dialog]')!.textContent).toContain('What the dots mean');
	expect(document.querySelector('li.here')!.textContent).toContain('Card bill');
	void unmount(app);
	flushSync();
	expect(wasSeen(HINT_DOTS)).toBe(true);
	document.body.innerHTML = '';
});
test('the tips take turns', () => {
	expect(new Set(TIPS.map((_, i) => tipAt(i * 9000))).size).toBe(TIPS.length);
});
