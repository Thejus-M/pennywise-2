import { describe, expect, it } from 'vitest';
import { allShops, categoryCounts, filterGoods, goodStats, priceChange, recentPurchases, relativeDay, shopName, shopNameMap, sortGoods, trendPoints, type Good } from './goods';

const goods: Good[] = [
	{
		key: 'tomato', name: 'tomato', category: 'Groceries', unit: 'kg', cheapest: 'green corner', lastPrice: 60, lastDate: '2026-11-10',
		shops: [
			{ shop: 'fresh mart', count: 1, avg: 124, min: 124, max: 124, last: 124, lastDate: '2026-11-01' },
			{ shop: 'green corner', count: 1, avg: 60, min: 60, max: 60, last: 60, lastDate: '2026-11-10' }
		],
		history: [
			{ shop: 'fresh mart', date: '2026-11-01', price: 124, receipt: 'a', line: 1 },
			{ shop: 'green corner', date: '2026-11-10', price: 60, receipt: 'b', line: 1 }
		]
	},
	{
		key: 'vodka', name: 'vodka', category: null, unit: 'l', cheapest: 'lulu', lastPrice: 860, lastDate: '2026-11-05',
		shops: [{ shop: 'lulu', count: 1, avg: 860, min: 860, max: 860, last: 860, lastDate: '2026-11-05' }],
		history: [{ shop: 'lulu', date: '2026-11-05', price: 860, receipt: 'c', line: 2 }]
	}
];

describe('goods filter', () => {
	it('matches the name, ignoring case', () => {
		expect(filterGoods(goods, { query: 'TOM' }).map((g) => g.key)).toEqual(['tomato']);
	});
	it('puts goods with no category under Uncategorized', () => {
		expect(filterGoods(goods, { category: 'Uncategorized' }).map((g) => g.key)).toEqual(['vodka']);
		expect(categoryCounts(goods)).toEqual({ Groceries: 1, Uncategorized: 1 });
	});
	it('filters by shop', () => {
		expect(filterGoods(goods, { shop: 'lulu' }).map((g) => g.key)).toEqual(['vodka']);
	});
	it('combines the parts', () => {
		expect(filterGoods(goods, { query: 'tomato', category: 'Uncategorized' })).toEqual([]);
	});
});

describe('goods helpers', () => {
	it('lists every shop once, sorted', () => {
		expect(allShops(goods)).toEqual(['fresh mart', 'green corner', 'lulu']);
	});
	it('sorts by price, cheapest first', () => {
		expect(sortGoods(goods, 'price').map((g) => g.key)).toEqual(['tomato', 'vodka']);
	});
	it('sorts by the most recent purchase', () => {
		expect(sortGoods(goods, 'recent').map((g) => g.key)).toEqual(['tomato', 'vodka']);
	});
	it('orders the trend oldest first', () => {
		const pts = [...goods[0].history].reverse();
		expect(trendPoints(pts).map((p) => p.date)).toEqual(['2026-11-01', '2026-11-10']);
	});
	it('gives the change from first to last price', () => {
		expect(priceChange(goods[0].history)).toBeCloseTo(-(124 - 60) / 124);
		expect(priceChange(goods[1].history)).toBeNull();
	});
	it('names a shop for display', () => {
		expect(shopName('green corner')).toBe('Green Corner');
	});
});

import { categoryList, parseGoodsParams } from './goods';

describe('goods category list and URL params', () => {
	it('lists categories by count with Uncategorized apart', () => {
		const list = categoryList(goods);
		expect(list.categories).toEqual([{ name: 'Groceries', n: 1 }]);
		expect(list.uncategorized).toBe(1);
	});
	it('reads the filter from the URL and falls back on a bad sort', () => {
		expect(parseGoodsParams(new URLSearchParams('q=tom&cat=Groceries&shop=lulu&sort=price'))).toEqual({
			query: 'tom', category: 'Groceries', shop: 'lulu', sort: 'price'
		});
		expect(parseGoodsParams(new URLSearchParams('sort=bogus')).sort).toBe('name');
	});
});

describe('goods list figures', () => {
	it('works out the stats from history when the snapshot lacks them', () => {
		const s = goodStats(goods[0]);
		expect(s.count).toBe(2);
		expect([s.min, s.max]).toEqual([60, 124]);
		expect(s.firstDate).toBe('2026-11-01');
		expect(s.lastShop).toBe('green corner');
		expect(s.cheapestPrice).toBe(60);
		expect(s.saving).toBeNull();
		expect(s.pos).toBe(0);
		expect(s.totalSpend).toBeNull();
	});
	it('names the saving when the last shop is not the cheapest', () => {
		const g: Good = {
			...goods[0],
			lastPrice: 124,
			history: [
				{ shop: 'green corner', date: '2026-11-01', price: 60, receipt: 'b', line: 1, qty: 2, amount: 120 },
				{ shop: 'fresh mart', date: '2026-11-10', price: 124, receipt: 'a', line: 1, qty: 1, amount: 124 }
			]
		};
		const s = goodStats(g);
		expect(s.lastShop).toBe('fresh mart');
		expect(s.saving).toBe(64);
		expect(s.totalSpend).toBe(244);
		expect(s.totalQty).toBe(3);
		expect(s.pos).toBe(1);
		expect(recentPurchases(g, 1)[0].shop).toBe('fresh mart');
	});
	it('reads printed shop names, title-casing all-caps ones', () => {
		expect(shopName('lulu', { lulu: 'LULU HYPERMARKET' })).toBe('Lulu Hypermarket');
		expect(shopName('dmart', { dmart: 'DMart' })).toBe('DMart');
		expect(shopName('green corner')).toBe('Green Corner');
		expect(shopNameMap([{ ...goods[0], shopNames: { a: 'A' } }, goods[1]])).toEqual({ a: 'A' });
	});
	it('says how long ago', () => {
		expect(relativeDay('2026-11-22', '2026-11-22')).toBe('today');
		expect(relativeDay('2026-11-21', '2026-11-22')).toBe('yesterday');
		expect(relativeDay('2026-11-17', '2026-11-22')).toBe('5d ago');
		expect(relativeDay('2026-10-25', '2026-11-22')).toBe('4w ago');
		expect(relativeDay('2026-06-22', '2026-11-22')).toBe('5mo ago');
		expect(relativeDay(null, '2026-11-22')).toBe('–');
	});
	it('sorts by most bought and by price rise, items without a figure last', () => {
		expect(sortGoods(goods, 'bought').map((g) => g.key)).toEqual(['tomato', 'vodka']);
		expect(sortGoods(goods, 'rise').map((g) => g.key)).toEqual(['tomato', 'vodka']);
		expect(sortGoods(goods, 'spend').map((g) => g.key)).toEqual(['tomato', 'vodka']);
	});
});
