// A list that did not load says so, and a sum below zero has its minus. Made-up data only.
import { beforeEach, expect, test, vi } from 'vitest';
import { flushSync, mount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/receipts'), params: {}, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import Receipts from '../../routes/receipts/+page.svelte';
import SalarySlip from '#lib/receipts/kinds/SalarySlip.svelte';
const snap = (o: any) => ({ transactions: [], trips: [], receipts: [], recurring: [], cards: [], failed: [], ...o });
beforeEach(() => { document.body.innerHTML = ''; store.wide = false; });

test('bills did not load: Receipts says so', () => {
	store.snap = snap({ failed: ['bills'] });
	mount(Receipts, { target: document.body }); flushSync();
	const t = document.querySelector('.list')?.textContent?.trim();
	expect(t).toMatch(/did not load/i);
});
test('a salary slip that works out below zero shows the minus', () => {
	store.snap = snap({});
	const receipt = { id: 'r', salary: { earnings: [], deductions: [], gross: 100_00, total_deductions: 250_00, net: 90_00 }, facts: { checks: [{ what: 'net', got_minor: -150_00, says_minor: 90_00, ok: false }] } };
	mount(SalarySlip, { target: document.body, props: { receipt } }); flushSync();
	expect(document.querySelector('.check')?.textContent).toMatch(/= [-−]150\.00/);
});
