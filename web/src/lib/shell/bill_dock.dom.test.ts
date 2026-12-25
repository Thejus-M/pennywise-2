// The pop-up of the bill that the model reads: on every page, with the model's own words.
import { flushSync, mount, unmount } from 'svelte';
import { afterEach, expect, test, vi } from 'vitest';
const says: Record<string, any> = {};
vi.mock('#lib/p2/bridge.ts', async (orig) => ({ ...(await orig<object>()), billLive: async (id: string) => says[id] ?? null }));
import { store } from '#lib/store.svelte.ts';
import BillDock from './BillDock.svelte';
(globalThis as any).ResizeObserver ??= class { observe() {} disconnect() {} };
let at: any;
afterEach(() => void unmount(at));
const text = () => document.body.textContent!.replace(/\s+/g, ' ');
const set = (receipts: any[]) => { store.snap = { receipts, txns: [], accounts: [] } as any; flushSync(); };

test('it shows the photo that is read, its words, and then the result', async () => {
	says.b = { stage: 'waiting', text: '', place: 1 };
	says.a = { stage: 'reading', step: 'think', text: '', thought: 'I see a bill of a demo shop', model: 'm:1', home: false, tokens: 40, tokens_in: 500, seconds: 10 };
	set([{ id: 'a', scanning: true }, { id: 'b', scanning: true }]); // b is the older one, but it only waits
	at = mount(BillDock, { target: document.body });
	await vi.waitFor(() => { flushSync(); expect(text()).toContain('I see a bill of a demo shop'); }, 4000);
	expect(text()).toContain('on the laptop');
	expect(text()).toContain('4 a second');
	set([{ id: 'a', merchant: 'Demo shop', total: 120 }, { id: 'b', merchant: 'Demo cafe', total: 80 }]);
	await vi.waitFor(() => { flushSync(); expect(text()).toContain('The bill is read'); });
});
