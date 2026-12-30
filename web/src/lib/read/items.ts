// The items of a bill from its printed lines, so that the user can share them out at once, on this device.
// A first look: each name and amount can be corrected on the split page, and the server's reading comes later.
import { totals } from './guess.ts';

export type Item = { description: string; amount: number; qty: number | null; rate: number | null };
export type Paper = {
	items: Item[];
	/** The bill's own sum of its items, when it prints one. */
	sub: number | null;
	/** What was paid: with tax and charges. */
	total: number | null;
	/** The tax that the bill prints: on top of the items, or in the prices already. */
	tax?: number;
};

const r2 = (n: number) => Math.round(n * 100) / 100;
const NUM = String.raw`(?:₹|rs\.?|inr)?\s?-?\d[\d,]*(?:\.\d{1,2})?(?:/-)?`;
/** The figures that end a line: "2 x 45.00 90.00", "1 320 320.00". */
const TAIL = new RegExp(String.raw`(?:^|\s)((?:${NUM}\s*(?:nos?\.?|pcs?\.?|plates?|x|×|\*|@|=|\|)?\s*)+)$`, 'i');
const figure = (t: string) => Number(t.replace(/[^\d.-]/g, '').replace(/^\.+|\.+$/g, ''));
const letters = (t: string) => t.match(/\p{L}/gu)?.length ?? 0;

const HEAD = [/\b(items?|name|description|particulars?|products?|dish)\b/i, /\b(qty|qnty|quantity|nos?)\b/i, /\b(rate|price|mrp)\b/i, /\b(amount|amt|total|value)\b/i];
export const isHead = (l: string) => HEAD.filter((re) => re.test(l)).length >= 2 && !/\d{2,}/.test(l);
const SUB = /\b(sub\s*-?\s*total|items?\s*total|gross\s*(?:total|amount)|taxable\s*(?:value|amount)|food\s*total|basic\s*amount)\b/i;
/** Below this line there are no items. */
const END = /^\W*(?:sub\s*-?\s*total|items?\s*total|grand\s*total|g\.?\s*total|net\s*(?:total|amount|amt|payable)|gross|taxable|total\b|bill\s*(?:amount|total)|amount\s*payable|to\s*pay|food\s*total|basic\s*amount|cgst|sgst|igst|gst\b|service\s*ch|discount|round|vat\b|tax\b)/i;
const NOT_ITEM = /\b(gstin?|fssai|invoice|bill\s*(?:no|date|#)|order\s*(?:no|id|#)|token|kot|table|covers?|pax|cashier|captain|waiter|steward|phone|ph|mob(?:ile)?|tel|date|time|dine\s*in|take\s*away|pincode|pin|road|street|floor|www|http|page|thank|visit|cash|upi|card|paid|change|balance|hsn|(?:delivery|packing|packaging|platform|handling|convenience|parcel)\s*(?:fee|charges?)|tip)\b|@/i;

/** "2 x Dal Fry", "3) Naan", "4 Roti": the number before a name. */
function lead(t: string): { n: number | null; times: boolean; name: string } {
	const m = /^\W*(\d{1,3})\s*([x×*]|[.):\]-])?\s*(?=\p{L})/iu.exec(t);
	return m ? { n: +m[1], times: /[x×*]/i.test(m[2] ?? ''), name: t.slice(m[0].length) } : { n: null, times: false, name: t.replace(/^[^\p{L}\d]+/u, '') };
}
const tidy = (t: string) => t.replace(/[\s.:|,*x×@=-]+$/u, '').replace(/\s+/g, ' ').trim();

/** The rupee sign is often read as a digit: "₹180.00" becomes "7180.00". The figure without it. */
const less = (v: number | null) => (v != null && /^[2378][1-9]\d/.test(String(v)) ? Number(String(v).slice(1)) : null);
/** The amount, and the count and rate that make it. A rupee sign that was read as a digit goes when the sum says so. */
function sums(nums: number[]): { amount: number; qty: number | null; rate: number | null } | null {
	const amount = nums.at(-1)!;
	const rest = nums.slice(0, -1);
	for (const a of [amount, less(amount)])
		if (a)
			for (const [i, x] of rest.entries())
				for (const y of rest.slice(i + 1))
					for (const [p, q] of [[x, y], [y, x], [x, less(y) ?? 0]])
						if (p > 0 && p < 100 && q > 0 && Math.abs(p * q - a) < 0.06) return { amount: a, qty: p, rate: q };
	if (!(amount > 0) || amount >= 1e6) return null;
	const n = rest.at(-1);
	if (n && Number.isInteger(n) && n < 100 && rest.length === 1) return { amount, qty: n, rate: r2(amount / n) };
	// "Dal Fry 1 180": one of it, and its rate that is the amount.
	return { amount, qty: null, rate: null };
}

export function itemsOf(lines: string[]): Paper {
	// The rupee sign is often read as F: "F180.00".
	const all = lines.map((l) => l.replace(/(^|\s)F\s?(?=\d[\d,]*(?:\.\d|\s|$))/g, '$1₹').replace(/\s+/g, ' ').trim());
	const top = all.findIndex(isHead);
	const from = top < 0 ? 0 : top + 1;
	const out: (Item & { lead: number | null; times: boolean })[] = [];
	let name = '';
	let end = all.length;
	for (let i = from; i < all.length; i++) {
		const l = all[i];
		if (!l) continue;
		if (END.test(l) && (out.length || top >= 0)) {
			end = i;
			break;
		}
		const tail = TAIL.exec(l);
		const words = tidy(tail ? l.slice(0, tail.index) : l);
		if (NOT_ITEM.test(l) || END.test(l)) {
			name = '';
			continue;
		}
		if (!tail) {
			// A name alone: its figures are on the next line, or it goes on from the line above.
			if (letters(words) >= 2) name = tidy(`${name} ${words}`);
			continue;
		}
		const nums = [...tail[1].matchAll(new RegExp(NUM, 'gi'))].map((m) => figure(m[0])).filter((n) => Number.isFinite(n));
		const s = nums.length ? sums(nums) : null;
		if (!s) continue;
		const own = letters(words) >= 2;
		if (own && name && out.length) out.at(-1)!.description += ' ' + name;
		const full = own ? words : name;
		name = '';
		if (letters(full) < 2) continue;
		const h = lead(full);
		// With no header, a line of the address with a number at its end is no item.
		if (top < 0 && nums.length === 1 && !/\.\d{2}(?:\/-)?$|₹|rs/i.test(l) && !h.times) continue;
		out.push({ description: tidy(h.name).slice(0, 80), amount: s.amount, qty: s.qty, rate: s.rate, lead: h.n, times: h.times });
	}
	if (name && out.length && letters(name) <= 24 && end < all.length) out.at(-1)!.description += ' ' + name;
	// 1, 2, 3 before the names count the lines; other numbers count the pieces.
	const led = out.filter((o) => o.lead != null);
	const counted = led.length > 1 && led.every((o, i) => i === 0 || o.lead! === led[i - 1].lead! + 1) && !led.some((o) => o.times);
	const items = out.map(({ lead: n, times, ...o }) => (n && o.qty == null && (times || !counted) && n < 100 ? { ...o, qty: n, rate: r2(o.amount / n) } : o));
	const subs = all.slice(end).filter((l) => SUB.test(l)).map((l) => [...l.matchAll(new RegExp(NUM, 'gi'))].map((m) => figure(m[0])).filter((v) => v > 0).at(-1)).filter((v): v is number => !!v);
	return { ...signs(items, subs, totals(all)), tax: taxOf(all.slice(end)) };
}

const TAX = /\b(?:c\s?gst|s\s?gst|i\s?gst|ut\s?gst|gst|vat|cess)\b/i;
/** CGST 2.5% 12.50 and SGST 2.5% 12.50: 25. A line that only names a number or a rate counts for nothing. */
function taxOf(lines: string[]): number {
	const rows = lines
		.filter((l) => TAX.test(l) && !/gst\s*(?:in\b|no\b|reg|number|#)|total|incl/i.test(l))
		.map((l) => ({ part: !/\b(?:gst|vat|cess)\b/i.test(l), v: [...l.replace(/\d+(?:\.\d+)?\s*%/g, ' ').matchAll(/\d[\d,]*\.\d{1,2}\b/g)].map((m) => figure(m[0])).at(-1) ?? 0 }));
	const sum = (part: boolean) => r2(rows.filter((x) => x.part === part).reduce((a, x) => a + x.v, 0));
	// "GST 25.00" beside its CGST and SGST is the same tax twice.
	return sum(true) || sum(false);
}

const add = (l: { amount: number }[]) => r2(l.reduce((a, o) => a + o.amount, 0));
/** Which figures have a rupee sign that was read as a digit: the bill's own sums say so, or else nothing changes. */
function signs(items: Item[], subs: number[], sums: number[]): Paper {
	const cut = (o: Item): Item => {
		const a = less(o.amount);
		return a == null ? o : { ...o, amount: a, rate: o.qty ? r2(a / o.qty) : null };
	};
	const both = (l: number[]) => l.flatMap((v) => [v, less(v)]).filter((v): v is number => v != null);
	const same = (a: number, b: number) => Math.abs(a - b) < 0.06;
	const totalFor = (sum: number) => both(sums).find((v) => v >= sum * 0.5 && v <= sum * 1.5) ?? sums[0] ?? null;
	const cuts = items.map(cut);
	const targets = subs.length ? both(subs) : both(sums.slice(0, 1));
	const plain = targets.find((v) => same(v, add(items)));
	if (items.length && plain != null) return { items, sub: subs.length ? plain : null, total: totalFor(plain) };
	// The smallest sum that some of the cuts reach: a sign that was read makes figures too large, never too small.
	const at = items.flatMap((o, i) => (cuts[i] !== o ? [i] : []));
	let best: { l: Item[]; sum: number } | null = null;
	if (at.length && at.length <= 14)
		for (let bits = 1; bits < 1 << at.length; bits++) {
			const l = items.map((o, i) => (at.includes(i) && bits & (1 << at.indexOf(i)) ? cuts[i] : o));
			const sum = add(l);
			if ((!best || sum < best.sum) && targets.some((v) => same(v, sum))) best = { l, sum };
		}
	if (best) return { items: best.l, sub: subs.length ? best.sum : null, total: totalFor(best.sum) };
	// No sum of the items to go by: with the sign cut they fit the total, and as they are they do not.
	const fit = (l: Item[], t: number[]) => t.some((v) => v >= add(l) - 0.06 && v <= add(l) * 1.3);
	if (!subs.length && !fit(items, sums) && fit(cuts, both(sums))) return { items: cuts, sub: null, total: totalFor(add(cuts)) };
	return { items, sub: subs[0] ?? null, total: items.length ? totalFor(add(items)) : (sums[0] ?? null) };
}

/** How the items and the bill fit: `left` is what the bill's own sum has more (or less) than the items found. */
export function fits(p: Paper): { ok: boolean; sum: number; left: number } {
	const sum = add(p.items);
	const says = p.sub ?? p.total;
	// With no sum of the items on the bill, the total may have tax on it: up to 30% more is no missing item.
	const left = says == null ? 0 : p.sub == null && says >= sum && says <= sum * 1.3 ? 0 : r2(says - sum);
	return { ok: p.items.length > 0 && Math.abs(left) < 0.06, sum, left };
}

export type SumCheck = {
	/** Lines whose count times rate is not their amount. */
	bad: { line: number; description: string; want: number; got: number }[];
	items: number;
	/** The bill's own sum of the items minus ours, when it prints one. */
	subOff: number | null;
	total: number;
	/** Tax on top of the items. */
	tax: number;
	/** The tax is in the prices: it is only shown. */
	taxIn: boolean;
	/** What is still not explained: charges, a discount, a missing item, or rounding when under ₹1. */
	other: number;
	ok: boolean;
};
/** The arithmetic of a bill: each line, the items against the bill's own sum, and tax against the total. */
export function sumCheck(lines: { line: number; description: string; amount: number; qty?: number | null; rate?: number | null }[], total: number, sub: number | null, tax: number): SumCheck {
	const bad = lines
		.filter((l) => l.qty != null && l.rate != null && l.qty > 0 && Math.abs(r2(l.qty * l.rate) - l.amount) >= 0.06)
		.map((l) => ({ line: l.line, description: l.description, want: r2(l.qty! * l.rate!), got: l.amount }));
	const items = r2(lines.reduce((a, l) => a + (Number(l.amount) || 0), 0));
	const subOff = sub == null ? null : r2(sub - items);
	const extra = r2(total - items);
	const t = r2(tax || 0);
	// No room for the tax above the items: it is in the prices.
	const taxIn = t > 0 && extra < t - 1;
	const other = r2(extra - (taxIn ? 0 : t));
	const ok = !bad.length && (subOff == null || Math.abs(subOff) < 0.06) && Math.abs(other) < 1;
	return { bad, items, subOff, total: r2(total), tax: taxIn ? 0 : t, taxIn, other, ok };
}
