// Cases a bug hunt proved wrong once: the People pages with the data a device saved before the update. Made-up data only.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { expect, it, vi } from 'vitest';
import { flushSync, mount } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), beforeNavigate: vi.fn(), afterNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/people/p1'), params: { id: 'p1' }, status: 200, state: {} } }));
vi.stubGlobal('matchMedia', (q: string) => ({ matches: false, media: q, addEventListener() {}, removeEventListener() {} }));
import { store } from '#lib/store.svelte.ts';
import List from '../../routes/people/+page.svelte';
import One from '../../routes/people/[id]/+page.svelte';
// The shape of a person in 6fdc25a^ snapshot.ts.
const old = () => (store.snap = { transactions: [], groups: [], failed: [], contacts: [], people: [{ id: 'p1', name: 'Asha', source: 'manual', count: 1, lastDate: '2026-12-01', owes: 300 }] } as any);
it('the list opens with data saved before the update', () => { document.body.innerHTML = ''; old(); store.offline = true; mount(List, { target: document.body }); flushSync(); expect(document.body.textContent).toContain('Asha'); });
it('the page of a person opens with data saved before the update', () => { document.body.innerHTML = ''; old(); store.offline = true; mount(One, { target: document.body }); flushSync(); expect(document.body.textContent).toContain('Asha'); });
