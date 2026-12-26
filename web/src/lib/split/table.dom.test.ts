// The table of the split page: people across, items down, and every column adds up. Made-up data only.
import { expect, test, vi } from 'vitest';
import { flushSync, mount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/split/a'), params: { id: 'a' }, status: 200, state: {} } }));
import { store } from '#lib/store.svelte.ts';
import Split from '../../routes/split/[id]/+page.svelte';

const rows = () => [...document.querySelectorAll('.tablecard tr')].slice(1).map((r) => [...r.querySelectorAll('th, td')].map((x) => x.textContent!.trim()));
const num = (s: string) => (s === '–' ? 0 : Number(s.replace(/[₹,]/g, '').replace('−', '-')));
const adds = () => {
	const all = rows();
	const foot = all.at(-1)!.slice(1).map(num);
	foot.forEach((t, i) => expect(all.slice(0, -1).reduce((a, r) => a + num(r[i + 1]), 0)).toBeCloseTo(t, 1));
	expect(foot.slice(0, -1).reduce((a, b) => a + b, 0)).toBeCloseTo(foot.at(-1)!, 1);
};

test('the table adds up in each column, and a tap on a cell takes a person off one item', () => {
	localStorage.setItem('pw.splitTable', '1');
	store.wide = true;
	const detail = { people: ['Asha', 'Ravi'], items: [{ line: 0, people: ['You', 'Asha', 'Ravi'], mode: 'even', values: {} }, { line: 1, people: ['Asha'], mode: 'even', values: {} }, { line: 2, people: [], mode: 'even', values: {} }], overrides: {} };
	store.snap = {
		transactions: [{ id: 'a', date: '2026-12-02', amount: -660, merchant: 'Shop', counterparty: 'Shop', groupKey: 'payee:Shop', category: '', bills: 1, split: { paid: 660, detail, people: [{ person: 'Asha', share: 330 }, { person: 'Ravi', share: 110 }] } }],
		receipts: [{ id: 'b', state: 'linked', transactionId: 'a', total: 660, items: [{ line: 0, description: 'Rice', amount: 300 }, { line: 1, description: 'Tea', amount: 200 }, { line: 2, description: 'Milk', amount: 100 }], readState: 'read' }],
		trips: [], recurring: [], cards: [], failed: [], people: [], groups: []
	} as any;
	mount(Split, { target: document.body });
	flushSync();
	expect(rows()[0].slice(0, 5)).toEqual(['Rice', '₹100.00', '₹100.00', '₹100.00', '₹300.00']);
	expect(rows()[2].slice(1, 4)).toEqual(['₹100.00', '–', '–']);
	adds();
	(document.querySelector('button[aria-label^="Ravi, Rice"]') as HTMLElement).click();
	flushSync();
	expect(rows()[0].slice(1, 4)).toEqual(['₹150.00', '₹150.00', '–']);
	adds();
});
