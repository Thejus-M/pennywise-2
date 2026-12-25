// The payments of one fetch: each says if it is new or was saved before.
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, expect, test, vi } from 'vitest';
const line = (state: string, text: string, amount_minor: number, account = 'Demo savings') => ({ account, on: '2026-12-03', text, amount_minor, balance_minor: null, txn_id: 'x', state, hidden: false });
const p2 = vi.fn(async (_: string) => ({ lines: [line('new', 'DEMO SHOP', -10000), line('saved', 'DEMO CAFE', -5000), line('saved', 'DEMO PAY', 900000, 'Demo card')] }));
vi.mock('#lib/p2/client.ts', () => ({ p2: (path: string) => p2(path) }));
import FetchLines from './FetchLines.svelte';

let at: any;
afterEach(() => void unmount(at));
const seen = () => [...document.querySelectorAll('li')].map((x) => `${x.querySelector('b')?.textContent} ${x.querySelector('.tag')?.textContent}`);

test('a fetch shows what is new and what was saved before', async () => {
	const log = { seq: 4, result: { run_id: 'r', accounts: [{ name: 'Demo savings', balance: { amount_minor: 87000, was_minor: 85000 }, card: null }] } };
	at = mount(FetchLines, { target: document.body, props: { bank: 'b1', log } });
	await vi.waitFor(() => { flushSync(); expect(seen()).toEqual(['DEMO SHOP New', 'DEMO CAFE Already saved', 'DEMO PAY Already saved']); });
	expect(p2).toHaveBeenCalledWith('/banks/b1/log/4/lines');
	expect(document.body.textContent).toContain('before: ₹850.00');
	const pick = (w: string) => { ([...document.querySelectorAll('button')].find((b) => b.textContent?.includes(w)) as HTMLElement).click(); flushSync(); };
	pick('New 1');
	expect(seen()).toEqual(['DEMO SHOP New']);
	pick('Saved 2');
	expect(seen()).toHaveLength(2);
});
