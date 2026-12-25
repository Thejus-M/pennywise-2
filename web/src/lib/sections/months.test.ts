import { beforeEach, expect, test } from 'vitest';
import { store } from '#lib/store.svelte.ts';
const t = (id: string, date: string, merchant: string) => ({ id, date, merchant, amount: -10, bank: 'SBI', last4: '1234', accountType: 'checking', status: 'settled', category: 'Food' });
beforeEach(() => {
	store.snap = { transactions: [t('a', '2026-12-02', 'Tea'), t('b', '2026-11-02', 'Tea'), t('c', '2026-10-02', 'Rice')], receipts: [] } as any;
	store.everyMonth = false;
	store.openId = null;
	store.clearFilters();
});
test('the list opens with one month, and that is not a filter to clear', () => {
	store.frameMonth();
	expect(store.oneMonth).toBe(true);
	expect(store.filterCount).toBe(0);
	expect(store.filterChips).toEqual([]);
	store.pickMonth('2026-11');
	expect(store.filtered.map((x: any) => x.id)).toEqual(['b']);
	store.setFilterPart('dir', 'out');
	store.resetFilters();
	expect([store.filter.month, store.filter.dir]).toEqual(['2026-11', 'any']);
	store.pickMonth('');
	store.frameMonth();
	expect(store.filtered.length).toBe(3);
});
test('a search looks in every month and gives the month back', () => {
	store.pickMonth('2026-12');
	store.search('rice');
	expect(store.filtered.map((x: any) => x.id)).toEqual(['c']);
	store.search('');
	expect(store.filter.month).toBe('2026-12');
});
test('a link to an older payment moves to its month and says nothing', () => {
	store.pickMonth('2026-12');
	store.showTransaction('c');
	expect([store.filter.month, store.openId]).toEqual(['2026-10', 'c']);
	expect(store.rows.some((r: any) => r.id === 'c')).toBe(true);
});
