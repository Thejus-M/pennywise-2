// Items (goods): one item name across every bill, with the price at each shop over time.
// Pure functions, tested in goods.test.ts. Prices are rupees per base unit (kg, l or each).

export type ShopStat = { shop: string; count: number; avg: number; min: number; max: number; last: number; lastDate: string | null };
/** One purchase. qty is in the base unit (0.5 for 500 ml) and amount is the bill line in rupees; both null when the bill has none. */
export type PricePoint = { shop: string; date: string | null; price: number; receipt: string; line: number; qty?: number | null; amount?: number | null };
/** The fields after `history` come from newer snapshots; older ones lack them, so each is optional. */
export type Good = {
	/** Names that the user joined with this item. */
	joined?: string[];
	key: string;
	name: string;
	category: string | null;
	unit: string | null;
	cheapest: string | null;
	lastPrice: number;
	lastDate: string | null;
	shops: ShopStat[];
	history: PricePoint[];
	cheapestPrice?: number | null;
	lastShop?: string | null;
	firstDate?: string | null;
	count?: number;
	min?: number;
	max?: number;
	totalQty?: number | null;
	totalSpend?: number | null;
	shopNames?: Record<string, string>;
};

export const UNCATEGORIZED = 'Uncategorized';
/** What a filter shows for it; the key stays. */
export const UNCATEGORIZED_LABEL = 'Other categories';

export const goodCategory = (g: Good): string => g.category || UNCATEGORIZED;

const titleCase = (s: string): string => s.toLowerCase().replace(/\b\w/g, (c) => c.toUpperCase());

/** The shop's printed name when known ('LULU' reads as 'Lulu'), else its key in title case. */
export function shopName(shop: string, names?: Record<string, string>): string {
	const printed = names?.[shop]?.trim();
	if (!printed) return titleCase(shop);
	return printed === printed.toUpperCase() ? titleCase(printed) : printed;
}

/** One map of shop key to printed name over all goods, for lists that span items. */
export function shopNameMap(goods: Good[]): Record<string, string> {
	const out: Record<string, string> = {};
	for (const g of goods) Object.assign(out, g.shopNames ?? {});
	return out;
}

/** The figures the list shows for one item. Older snapshots lack some, so they are worked out from history here. */
export type GoodStats = {
	count: number;
	min: number;
	max: number;
	firstDate: string | null;
	lastShop: string | null;
	cheapestPrice: number | null;
	totalSpend: number | null;
	totalQty: number | null;
	change: number | null;
	/** Rupees per unit saved by buying at the cheapest shop instead of where it was last bought. Null when the same shop. */
	saving: number | null;
	/** Where the last price sits between the low and the high, 0 to 1. */
	pos: number;
};

export function goodStats(g: Good): GoodStats {
	const h = trendPoints(g.history);
	const vals = h.map((p) => p.price);
	const min = g.min ?? (vals.length ? Math.min(...vals) : g.lastPrice);
	const max = g.max ?? (vals.length ? Math.max(...vals) : g.lastPrice);
	const lastShop = g.lastShop ?? h.at(-1)?.shop ?? null;
	const cheapestPrice = g.cheapestPrice ?? g.shops.find((s) => s.shop === g.cheapest)?.avg ?? null;
	const sum = (xs: (number | null | undefined)[]) => (xs.length && xs.every((x) => x != null) ? xs.reduce<number>((a, x) => a + (x as number), 0) : null);
	const lastAtShop = g.shops.find((s) => s.shop === lastShop)?.last ?? g.lastPrice;
	const saving = lastShop && g.cheapest && lastShop !== g.cheapest && cheapestPrice != null && lastAtShop > cheapestPrice ? lastAtShop - cheapestPrice : null;
	return {
		count: g.count ?? h.length,
		min,
		max,
		firstDate: g.firstDate ?? h[0]?.date ?? null,
		lastShop,
		cheapestPrice,
		totalSpend: g.totalSpend !== undefined ? g.totalSpend : sum(h.map((p) => p.amount)),
		totalQty: g.totalQty !== undefined ? g.totalQty : sum(h.map((p) => p.qty)),
		change: priceChange(h),
		saving,
		pos: max > min ? (g.lastPrice - min) / (max - min) : 0.5
	};
}

/** 'today', 'yesterday', '5d ago', '3w ago', '4mo ago', '2y ago'. Both dates are YYYY-MM-DD. */
export function relativeDay(iso: string | null | undefined, today: string): string {
	if (!iso) return '–';
	const d = Math.round((Date.parse(today + 'T00:00:00Z') - Date.parse(iso.slice(0, 10) + 'T00:00:00Z')) / 86400000);
	if (Number.isNaN(d)) return iso;
	if (d <= 0) return 'today';
	if (d === 1) return 'yesterday';
	if (d < 14) return d + 'd ago';
	if (d < 60) return Math.round(d / 7) + 'w ago';
	if (d < 730) return Math.round(d / 30) + 'mo ago';
	return Math.round(d / 365) + 'y ago';
}

/** The latest purchases, newest first. */
export function recentPurchases(g: Good, n = 5): PricePoint[] {
	return trendPoints(g.history).reverse().slice(0, n);
}

export type GoodsFilter = { query?: string; category?: string; shop?: string };

/** Goods that match every part of the filter. An empty part matches all. */
export function filterGoods(goods: Good[], f: GoodsFilter): Good[] {
	const q = (f.query ?? '').trim().toLowerCase();
	return goods.filter(
		(g) =>
			(!q || g.name.toLowerCase().includes(q)) &&
			(!f.category || goodCategory(g) === f.category) &&
			(!f.shop || g.shops.some((s) => s.shop === f.shop))
	);
}

/** How many goods each category has, Uncategorized included. */
export function categoryCounts(goods: Good[]): Record<string, number> {
	const out: Record<string, number> = {};
	for (const g of goods) out[goodCategory(g)] = (out[goodCategory(g)] ?? 0) + 1;
	return out;
}

/** Every shop that sold any of the goods, in name order. */
export function allShops(goods: Good[]): string[] {
	return [...new Set(goods.flatMap((g) => g.shops.map((s) => s.shop)))].sort();
}

export type GoodsSort = 'name' | 'price' | 'recent' | 'bought' | 'spend' | 'rise';

/** Sort: by name, by last price (cheapest first), most recent purchase, most bought, biggest spend or biggest price rise first.
 * Items without the figure (no spend, one purchase) go last, in name order. */
export function sortGoods(goods: Good[], by: GoodsSort): Good[] {
	const out = [...goods];
	const byName = (a: Good, b: Good) => a.name.localeCompare(b.name);
	const desc = (f: (g: Good) => number | null) => (a: Good, b: Good) => {
		const x = f(a), y = f(b);
		if (x == null && y == null) return byName(a, b);
		if (x == null) return 1;
		if (y == null) return -1;
		return y - x || byName(a, b);
	};
	if (by === 'price') out.sort((a, b) => a.lastPrice - b.lastPrice || byName(a, b));
	else if (by === 'recent') out.sort((a, b) => String(b.lastDate ?? '').localeCompare(String(a.lastDate ?? '')) || byName(a, b));
	else if (by === 'bought') out.sort(desc((g) => g.count ?? g.history.length));
	else if (by === 'spend') out.sort(desc((g) => goodStats(g).totalSpend));
	else if (by === 'rise') out.sort(desc((g) => priceChange(g.history)));
	else out.sort(byName);
	return out;
}

/** Price against the time, in order: the points of the trend line. Index 0 is the oldest. */
export function trendPoints(history: PricePoint[]): PricePoint[] {
	return [...history].sort((a, b) => String(a.date ?? '').localeCompare(String(b.date ?? '')));
}

/** The price change from the first to the last purchase, as a fraction (0.2 = 20 % up). Null with fewer than 2. */
export function priceChange(history: PricePoint[]): number | null {
	const pts = trendPoints(history);
	if (pts.length < 2 || !pts[0].price) return null;
	return (pts[pts.length - 1].price - pts[0].price) / pts[0].price;
}

/** The category chips: each category with its count, largest first; Uncategorized apart. */
export function categoryList(goods: Good[]): { categories: { name: string; n: number }[]; uncategorized: number } {
	const counts = categoryCounts(goods);
	const categories = Object.keys(counts)
		.filter((name) => name !== UNCATEGORIZED)
		.map((name) => ({ name, n: counts[name] }))
		.sort((a, b) => b.n - a.n || a.name.localeCompare(b.name));
	return { categories, uncategorized: counts[UNCATEGORIZED] ?? 0 };
}

/** The item's URL-free sort key for the list, as the sort select names it. */
export const SORTS: { id: GoodsSort; label: string }[] = [
	{ id: 'name', label: 'Name' },
	{ id: 'price', label: 'Lowest price' },
	{ id: 'recent', label: 'Recent' },
	{ id: 'bought', label: 'Most bought' },
	{ id: 'spend', label: 'Most spent' },
	{ id: 'rise', label: 'Price rise' }
];

/** Reads the filter and sort from URL search params (q, cat, shop, sort). Unknown values fall back. */
export function parseGoodsParams(p: URLSearchParams): { query: string; category: string; shop: string; sort: GoodsSort } {
	const sort = (p.get('sort') ?? 'name') as GoodsSort;
	return {
		query: p.get('q') ?? '',
		category: p.get('cat') ?? '',
		shop: p.get('shop') ?? '',
		sort: SORTS.some((s) => s.id === sort) ? sort : 'name'
	};
}

/** An SVG path of the price history in a w×h box, oldest on the left. Empty with fewer than 2 purchases. */
export function sparkPath(history: PricePoint[], w: number, h: number, pad = 2): { d: string; last: { x: number; y: number } | null } {
	const pts = trendPoints(history);
	if (pts.length < 2) return { d: '', last: null };
	const vals = pts.map((p) => p.price);
	const lo = Math.min(...vals);
	const hi = Math.max(...vals);
	const xy = pts.map((p, i) => ({
		x: pad + (i / (pts.length - 1)) * (w - pad * 2),
		y: hi > lo ? h - pad - ((p.price - lo) / (hi - lo)) * (h - pad * 2) : h / 2
	}));
	return { d: xy.map((o, i) => `${i ? 'L' : 'M'}${o.x.toFixed(1)},${o.y.toFixed(1)}`).join(''), last: xy[xy.length - 1] };
}

/** '1.5 kg', '3', '0.25 l': the total quantity in its base unit, up to 2 decimals. */
export function formatQty(qty: number | null | undefined, unit: string | null | undefined): string {
	if (qty == null) return '–';
	const n = String(Math.round(qty * 100) / 100);
	return !unit || unit === 'each' ? n : n + ' ' + unit;
}
