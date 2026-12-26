// The dots on a transfer: a card bill has two at most, and a tap says what they mean.
import { flushSync, mount, unmount } from 'svelte';
import { expect, test } from 'vitest';
import TransferRow from '#lib/sections/TransferRow.svelte';
import { M, store } from '#lib/store.svelte.ts';
import { HINT_DOTS, TIPS, tipAt, wasSeen } from '#lib/tips.svelte.ts';

const bank = { id: 't1', date: '2026-12-05', amount: -100, currency: 'INR', merchant: 'CARD BILL', bank: 'SBI', accountType: 'savings', last4: '1111', balance: 5 };
const card = { id: 't2', date: '2026-12-05', amount: 100, currency: 'INR', merchant: 'PAYMENT', bank: 'HDFC', accountType: 'credit', last4: '2222' };
const lit = () => [...document.querySelectorAll('button.pips i')].map((i) => i.classList.contains('on'));
const row = (x: any) => {
	const app = mount(TransferRow, { target: document.body, props: { x } });
	flushSync();
	return app;
};

test('a card bill has one dot for each side: the card is not fetched, so its dot is off', () => {
	localStorage.clear();
	const t = { ...bank, transferSelf: true, transferCard: true, transferOther: 'HDFC', transferTo: '2222' };
	const app = row(M.collapseTransfers([t], [], [t])[0]);
	expect(lit()).toEqual([true, false]);
	document.querySelector<HTMLButtonElement>('button.pips')!.click();
	flushSync();
	expect(store.openId, 'the row stays closed').toBeFalsy();
	expect(document.querySelector('[role=dialog]')!.textContent).toContain('What the dots mean');
	expect(document.querySelector('li.here')!.textContent).toContain('The card is not fetched yet');
	void unmount(app);
	flushSync();
	expect(wasSeen(HINT_DOTS)).toBe(true);
	document.body.innerHTML = '';
});
test('both dots are on when both sides are here, however they were matched', () => {
	for (const matchedBy of ['card', 'user', 'ref']) {
		const app = row({ id: 'x', isTransfer: true, matchedBy, out: bank, in: card });
		expect(lit(), matchedBy).toEqual([true, true]);
		void unmount(app);
		document.body.innerHTML = '';
	}
});
test('a transfer between two bank accounts keeps three dots', () => {
	const app = row({ id: 'x', isTransfer: true, matchedBy: 'self', out: bank, in: { ...card, accountType: 'savings' } });
	expect(lit()).toEqual([true, true, false]);
	void unmount(app);
	document.body.innerHTML = '';
});
test('the tips take turns', () => {
	expect(new Set(TIPS.map((_, i) => tipAt(i * 9000))).size).toBe(TIPS.length);
});
