// A paid card bill whose card is not fetched keeps the name of a card bill.
import { flushSync, mount, unmount } from 'svelte';
import { expect, test } from 'vitest';
import TransferRow from './TransferRow.svelte';
import { M } from '#lib/store.svelte.ts';

const row = (more: object) => {
	const t = { id: 't1', date: '2026-11-05', amount: -100, currency: 'INR', merchant: 'CARD BILL', bank: 'SBI', accountType: 'savings', last4: '1111', balance: 5, transferSelf: true, transferOther: '', ...more };
	const app = mount(TransferRow, { target: document.body, props: { x: M.collapseTransfers([t], [], [t])[0] } });
	flushSync();
	const label = document.querySelector('[data-row]')!.getAttribute('aria-label')!;
	void unmount(app);
	document.body.innerHTML = '';
	return label;
};
test('a paid card bill with no card here says so', () => {
	expect(row({ transferCard: true })).toMatch(/to Credit card\. card bill$/);
	expect(row({ transferCard: true, transferOther: 'HDFC', transferTo: '2222' })).toMatch(/to HDFC ••2222\. card bill$/);
	expect(row({})).toMatch(/to Other bank\. one side$/);
});

test('money to UPI Lite names UPI Lite, and waits for no other bank', () => {
	expect(row({ transferLite: true })).toMatch(/to UPI Lite\. top-up$/);
});
