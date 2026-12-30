// What the printed text of a bill says: the total, the day and the shop. The arithmetic of the full
// reader is not here, so this is a first look only: the user sees it as "not checked yet".

import { isHead } from './items.ts';

export type Paid = { id: string; date: string; amount: number; name: string }; // amount in rupees, money out is negative
export type Guess = { total: number | null; date: string | null; shop: string | null; payment: string | null };

const MONEY = /(?:₹|rs\.?|inr)\s*[\d,]*\d(?:\.\d{1,2})?|\d[\d,]*\.\d{2}(?!\d)|(?<![\w.%])[%£¥]\d[\d,]*(?:\.\d{1,2})?/gi;
const LOOSE = /(?:₹|rs\.?|inr)?\s*(?<!\d|\d\.)\d[\d,]*(?:\.\d{1,2})?(?![\d.]*[%\d])/gi;
/** The best word first. */
const TOTAL = [
	/grand\s*total/i, /\bg\.?\s*total/i, /net\s*(?:payable|amount|amt)/i, /(?:amount|total|bill)\s*(?:payable|paid|to pay)/i, /\bto\s*pay\b/i,
	/(?:total|bill|invoice)\s*amount/i, /(?<!sub\s*-?|item\s*|mrp\s*|tax\s*|gst\s*)\btotal\b(?!\s*(?:qty|qnt|quantity|items?|savings?|tax|gst|discount))/i, /\bpaid\b/i
];
const OTHER = /sub\s*-?total|item\s*total|discount|round|taxable|cgst|sgst|igst|cess|saved|saving|change|tender|balance|mrp/i;

const value = (t: string) => Number(t.replace(/^\D+/, '').replace(/,/g, ''));
const found = (line: string, re: RegExp) => [...line.matchAll(re)].map((m) => value(m[0])).filter((v) => v > 0 && v < 1e7);

/** Every total the bill may have, the best first. */
export function totals(lines: string[]): number[] {
	const out: number[] = [];
	for (const label of TOTAL) {
		const here: number[] = [];
		lines.forEach((line, i) => {
			const m = label.exec(line);
			if (!m) return;
			// "Payable by 15 Dec 2026" and "431.00 UPI Ref 998877" name no other sum.
			const rest = DATES.reduce((t, re) => t.replace(re, ' '), line.slice(m.index + m[0].length));
			const money = found(rest, MONEY);
			const own = money.length ? money : found(rest, LOOSE);
			// The last figure of the line: a rate or a count comes before it.
			if (own.length) return void here.push(own.at(-1)!);
			for (const near of [lines[i + 1], lines[i + 2], lines[i - 1]]) {
				if (!near || OTHER.test(near) || TOTAL.some((t) => t.test(near))) continue;
				const v = found(near, MONEY);
				if (v.length) return void here.push(v.at(-1)!);
			}
		});
		out.push(...here.sort((a, b) => b - a));
	}
	return [...new Set(out)];
}

const MONTHS = 'jan feb mar apr may jun jul aug sep oct nov dec'.split(' ');
const DATES = [
	/(?<!\d)(?<y>20\d\d)[-/.](?<m>\d{1,2})[-/.](?<d>\d{1,2})(?!\d)/g,
	/(?<!\d)(?<d>\d{1,2})\s?[-/.]\s?(?<m>\d{1,2})\s?[-/.]\s?(?<y>20\d\d|\d\d)(?!\d)/g,
	/(?<!\d)(?<d>\d{1,2})(?:st|nd|rd|th)?[\s/.,-]*(?<w>jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*[\s/.,'-]*(?<y>20\d\d|\d\d(?!\s?[:\d]))?/gi,
	/\b(?<w>jan|feb|mar|apr|may|jun|jul|aug|sep|oct|nov|dec)[a-z]*[\s.]*(?<d>\d{1,2})(?:st|nd|rd|th)?(?!\d)(?:[\s,]+(?<y>20\d\d))?/gi
];
const day = (t: string) => Date.parse(t + 'T00:00:00Z') / 864e5;

/** The day of the bill: beside the word "date" first, never after `last` (the day the photo was made). */
export function dateOf(lines: string[], last: string): string | null {
	const all: { on: string; named: boolean }[] = [];
	for (const line of lines)
		for (const re of DATES)
			for (const m of line.matchAll(re)) {
				const g = m.groups!;
				const mo = g.w ? MONTHS.indexOf(g.w.toLowerCase()) + 1 : +g.m;
				const make = (y: number) => `${y}-${String(mo).padStart(2, '0')}-${g.d.padStart(2, '0')}`;
				let y = g.y ? +g.y % 100 + 2000 : +last.slice(0, 4);
				if (!g.y && make(y) > last) y--;
				const on = make(y);
				const real = new Date(on + 'T00:00:00Z');
				if (isNaN(+real) || real.toISOString().slice(0, 10) !== on || on > last || day(last) - day(on) > 1100) continue;
				all.push({ on, named: /\b(date|dt|dated|on|placed|ordered)\b/i.test(line) && !/exp|mfg|best before/i.test(line) });
			}
	return (all.find((d) => d.named) ?? all[0])?.on ?? null;
}

const NO_SHOP = /gst|invoice|bill\s*(no|to)|date|phone|ph:|mob|fssai|\btel\b|www\.|@|^to\s*:|counter|cashier|order|summary|details|deliver|arriv|receipt|welcome|thank|\d{4,}|^(tax|cash|memo|retail|bill)\b/i;
export function shopOf(lines: string[]): string | null {
	for (const raw of lines.slice(0, 12)) {
		const t = raw.trim();
		const abc = t.match(/\p{L}/gu)?.length ?? 0;
		if (abc >= 4 && abc >= t.length * 0.6 && t.length <= 48 && !NO_SHOP.test(t) && !isHead(t)) return t;
	}
	return null;
}

const plain = (s: string) => s.toLowerCase().replace(/[^\p{L}\d]/gu, '');

/** The rupee sign is often read as a digit: "₹153.00" becomes "2153.00". The figure without it, when it can be so. */
const noSign = (v: number) => {
	const t = v.toFixed(2);
	return /^[2378][1-9]\d/.test(t) ? Number(t.slice(1)) : null;
};
/** The figures that stand somewhere with no sign before them. A sign that was read is no digit. */
const bare = (lines: string[]) => new Set(lines.flatMap((l) => [...l.matchAll(LOOSE)].filter((m) => !/^(₹|rs|inr)/i.test(m[0].trim())).map((m) => value(m[0]))));
/** The totals again, each without its false first digit when the rest of the bill says so. */
function signs(lines: string[], sums: number[]): number[] {
	const all = lines.flatMap((l) => found(l, LOOSE));
	const free = bare(lines);
	return [...new Set(sums.map((v) => {
		const less = free.has(v) ? noSign(v) : null;
		// Another figure (the sum before rounding, what was paid) is as good as the same, and nothing is near the big one.
		const near = (x: number, by = 1) => all.some((y) => y !== v && Math.abs(y - x) < by);
		return less != null && near(less) && !near(v, v / 50) ? less : v;
	}))];
}

/** The payment of this bill: its exact amount is printed there and its day is near. */
export function paymentOf(lines: string[], near: string, sums: number[], paid: Paid[], dated: boolean, photo = true): Paid | null {
	const text = plain(lines.join(' '));
	const printed = new Set(lines.flatMap((l) => found(l, LOOSE)).map((v) => Math.round(v * 100)));
	const top = Math.max(0, ...printed);
	const free = bare(lines);
	const less = (v: number) => (photo && free.has(v) ? noSign(v) : null);
	for (const v of sums) for (const x of [v, less(v)]) if (x) printed.add(Math.round(x * 100));
	const rate = (p: Paid) => {
		const sum = Math.round(-p.amount * 100);
		const off = Math.abs(day(p.date) - day(near));
		if (sum <= 0 || off > (dated ? 5 : 45) || !printed.has(sum)) return -1;
		const at = sums.findIndex((s) => [s, less(s)].some((x) => x != null && Math.round(x * 100) === sum));
		// The bill names its total: a payment of another sum is not of this bill.
		if (sums.length && at < 0) return -1;
		const name = plain(p.name).slice(0, 6);
		return (at === 0 ? 6 : at > 0 ? 4 : 0) + (name.length > 3 && text.includes(name) ? 4 : 0) + (sum >= 10000 && sum % 100 ? 2 : 0) + (sum === top ? 1 : 0) + (off <= 1 ? 2 : off <= 5 ? 1 : 0);
	};
	const best = paid.map((p) => ({ p, n: rate(p) })).filter((x) => x.n >= 4).sort((a, b) => b.n - a.n);
	// Two that fit as well: the user picks, not this.
	return best.length && best[0].n > (best[1]?.n ?? -1) ? best[0].p : null;
}

/** `made`: the day of the photo or file. `photo`: the letters were read from a picture, so one can be wrong. */
export function guess(lines: string[], made: string, paid: Paid[] = [], photo = true): Guess {
	const sums = photo ? signs(lines, totals(lines)) : totals(lines);
	const date = dateOf(lines, made);
	const pay = paymentOf(lines, date ?? made, sums, paid, !!date, photo);
	// The payment names the sum only when the bill does not, or when it is the total without a false first digit.
	const total = pay && (!sums.length || noSign(sums[0]) === -pay.amount) ? -pay.amount : (sums[0] ?? null);
	return { total, date, shop: shopOf(lines), payment: pay?.id ?? null };
}
