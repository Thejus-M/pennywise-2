// Sharing a split with friends: the whole split or one person's part, as text or as a PNG image.
// Everything is built in the browser from the saved split (txn.split) and the linked bill.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { lineShares, splitBreakdown, splitColor, splitShares } from './maths';

export type ShareLine = { description: string; amount: number; /** How many, at what price each, as the bill prints them. */ qty?: number | null; rate?: number | null; shares: { name: string; amount: number; pct: number }[] };
export type SharePerson = { name: string; total: number; settled: boolean; you: boolean };
export type ShareModel = {
	merchant: string;
	date: string;
	paid: number;
	lines: ShareLine[];
	extras: number;
	extrasParts: { label: string; amount: number }[];
	sharing: string[];
	/** Each person's part of tax and charges. */
	extraOf: Record<string, number>;
	/** Tax follows what each person had; else it is equal. */
	taxByItems: boolean;
	/** The split says who had which line. */
	byItem: boolean;
	/** Each person's part of each tax line. */
	extraLines: Record<string, { label: string; amount: number }[]>;
	people: SharePerson[];
	order: string[];
};

const r2 = (n: number) => Math.round(n * 100) / 100;
/** "2 × ₹120.00", or '' for one piece with no price each. */
export function qtyOf(l: { qty?: number | null; rate?: number | null; amount?: number; of?: number }): string {
	const q = Number(l.qty) || 0;
	const each = Number(l.rate) || (q > 1 ? r2(Number(l.of ?? l.amount) / q) : 0);
	if (q > 1 || (q && each && Math.abs(q - 1) > 1e-9)) return `${+q.toFixed(3)} × ${money(each)}`;
	return '';
}
export { money } from '../format.ts';
import { money } from '../format.ts';

/** The bill's own tax and charge lines (CGST, SGST, IGST, cess per rate, fees, discount, round off). */
export function billExtras(receipt: any): { label: string; amount: number }[] {
	const out: { label: string; amount: number }[] = [];
	for (const t of receipt?.taxes ?? []) {
		const half = Number(t.rate) ? ` ${Number(t.rate) / (t.igst ? 1 : 2)}%` : '';
		for (const [k, label] of [['cgst', 'CGST'], ['sgst', 'SGST'], ['igst', 'IGST'], ['cess', 'Cess']]) {
			const v = Number(t[k]);
			if (v) out.push({ label: label + (k === 'cess' ? '' : half), amount: v });
		}
	}
	for (const f of receipt?.fees ?? []) {
		const v = Number(f.amount);
		if (v) out.push({ label: String(f.label || f.name || 'Charges'), amount: v });
	}
	if (Number(receipt?.discount)) out.push({ label: 'Discount', amount: -Math.abs(Number(receipt.discount)) });
	if (Number(receipt?.roundOff)) out.push({ label: 'Round off', amount: Number(receipt.roundOff) });
	return out;
}

/** What a split looks like for sharing. `receipt` may be null (then one "Whole bill" line). */
export function shareModel(merchant: string, date: string, split: any, receipt: any): ShareModel {
	const paid = Number(split?.paid) || 0;
	const detail = split?.detail ?? null;
	const items = (receipt?.items ?? []).filter((i: any) => Number(i.amount) > 0);
	const src = items.length ? items : [{ line: 1, description: 'Whole bill', amount: paid }];
	const others: string[] = detail?.people ?? (split?.people ?? []).map((p: any) => p.person);
	const order = ['You', ...others];
	const bare = src.map((i: any) => ({ line: i.line, amount: Number(i.amount) }));
	const d = detail ?? { people: others, items: [] };
	/** Split as a whole (percent, amount, shares): no item belongs to one person. */
	const byItem = !!detail && !detail.whole;
	const res: any = splitShares(bare, d, paid);
	const lines = src.map((i: any) => ({
		description: String(i.description || 'Item'),
		amount: Number(i.amount),
		qty: Number(i.qty ?? i.quantity) || null,
		rate: Number(i.rate ?? i.unit_price) || null,
		shares: byItem ? lineShares(detail, i.line, Number(i.amount)) : []
	}));
	const sum = lines.reduce((a: number, l: ShareLine) => a + l.amount, 0);
	const extras = r2(paid - sum);
	// the bill's own tax lines (CGST, SGST, service), when it has them
	const extrasParts: { label: string; amount: number }[] = [];
	extrasParts.push(...billExtras(receipt));
	const saved: Record<string, any> = Object.fromEntries((split?.people ?? []).map((p: any) => [p.person, p]));
	const people: SharePerson[] = order.map((n) => ({
		name: n,
		total: n === 'You' ? Number(split?.myShare) || 0 : Number(saved[n]?.share ?? res.shares?.[n] ?? 0),
		settled: !!saved[n]?.settled,
		you: n === 'You'
	}));
	return {
		merchant, date, paid, lines, extras, extrasParts, sharing: res.sharing ?? [], order,
		people: people.filter((p) => !p.you || !res.youOut),
		extraOf: res.extraOf ?? {},
		taxByItems: res.extrasMode === 'percent',
		byItem: byItem && !!detail.items?.length,
		extraLines: Object.fromEntries(order.map((n) => [n, extrasParts.length ? splitBreakdown(bare, d, paid, n, extrasParts).extras : []]))
	};
}

/** One person's lines (with their ₹ on each), their part of tax and charges, and what a typed total changes:
 *  the rows always add up to the total, to the paisa. */
export function personPart(m: ShareModel, name: string) {
	const lines = m.lines
		.map((l) => ({ description: l.description, qty: l.qty, rate: l.rate, of: l.amount, n: l.shares.length, amount: l.shares.find((s) => s.name === name)?.amount ?? 0 }))
		.filter((l) => l.amount > 0);
	const p = m.people.find((x) => x.name === name);
	const total = p?.total ?? 0;
	let extra = m.byItem ? (m.extraOf[name] ?? 0) : 0;
	let adjust = m.byItem ? r2(total - lines.reduce((a, l) => a + l.amount, 0) - extra) : 0;
	// A few paise of rounding go into the tax row.
	if (extra && Math.abs(adjust) < 0.05) {
		extra = r2(extra + adjust);
		adjust = 0;
	}
	const parts = extra ? (m.extraLines[name] ?? []) : [];
	const extraParts = parts.length === m.extrasParts.length ? parts.map((x) => ({ ...x })) : [];
	if (extraParts.length) {
		const last = extraParts[extraParts.length - 1];
		last.amount = r2(last.amount + extra - extraParts.reduce((a, x) => a + x.amount, 0));
	}
	return { lines, extra, extraParts, adjust, adjustLabel: Math.abs(adjust) < 0.05 ? 'Rounding' : 'Change to the agreed total', total, settled: p?.settled ?? false };
}

const nameOf = (n: string) => (n === 'You' ? 'Me' : n);

const first = (n: string) => (n === 'You' ? 'Me' : n.split(' ')[0]);
const sharedBy = (n: number) => (n > 1 ? ` (${n} people)` : '');
const partsText = (parts: { label: string; amount: number }[]) => (parts.length ? ' — ' + parts.map((x) => `${x.label} ${money(x.amount)}`).join(', ') : '');

/** How tax and charges are shared: "₹5.00 each", or each person's own part. */
function extrasBy(m: ShareModel): string {
	if (!m.byItem) return '';
	if (m.sharing.length < 2) return ` — ${first(m.sharing[0] ?? 'You')}`;
	if (!m.taxByItems) return `${sharedBy(m.sharing.length)}, ${money(m.extraOf[m.sharing[0]] ?? 0)} each`;
	return `, by what each had: ${m.sharing.map((n) => `${first(n)} ${money(m.extraOf[n] ?? 0)}`).join(', ')}`;
}

/** The text to send: one person's part, or the whole split with every item and who had it. */
export function shareText(m: ShareModel, person?: string): string {
	const head = `${m.merchant} · ${m.date}\nBill ${money(m.paid)}`;
	if (person && person !== 'You') {
		const p = personPart(m, person);
		const out = [head, '', `${nameOf(person)}'s part`];
		for (const l of p.lines) out.push(`• ${l.description}${qtyOf(l) ? ' (' + qtyOf(l) + ')' : ''}${sharedBy(l.n)}: ${money(l.amount)}${Math.abs(l.amount - l.of) > 0.005 ? ' of ' + money(l.of) : ''}`);
		if (Math.abs(p.extra) >= 0.01) out.push(`• ${p.extra < 0 ? 'Discount' : 'Tax and charges'}${m.taxByItems ? ' (by what each had)' : sharedBy(m.sharing.length)}: ${money(p.extra)}${partsText(p.extraParts)}`);
		if (p.adjust) out.push(`• ${p.adjustLabel}: ${money(p.adjust)}`);
		out.push('', `Total: ${money(p.total)}${p.settled ? ' (paid back, thanks!)' : ''}`);
		return out.join('\n');
	}
	// Nobody shares it: only the bill.
	const alone = m.people.every((p) => p.you);
	const out = [head, '', `Items (${m.lines.length})`];
	for (const l of m.lines) {
		const same = l.shares.length > 1 && l.shares.every((x) => Math.abs(x.amount - l.shares[0].amount) < 0.005);
		const who = !m.byItem ? '' : !l.shares.length ? 'Me' : same ? `${money(l.shares[0].amount)} each: ${l.shares.map((x) => first(x.name)).join(', ')}` : l.shares.map((x) => `${first(x.name)} ${money(x.amount)}`).join(', ');
		out.push(`• ${l.description}${qtyOf(l) ? ' ' + qtyOf(l) + ' =' : ''} ${money(l.amount)}${sharedBy(l.shares.length)}${who && ' — ' + who}`);
	}
	if (Math.abs(m.extras) >= 0.01) out.push(`• ${m.extras < 0 ? 'Discount' : 'Tax and charges'} ${money(m.extras)}${extrasBy(m)}${partsText(m.extrasParts)}`);
	if (alone) return out.join('\n');
	out.push('', 'Totals');
	for (const p of m.people) out.push(`${nameOf(p.name)}: ${money(p.total)}${p.you ? '' : p.settled ? ' ✓ paid' : ''}`);
	const owed = m.people.filter((p) => !p.you && !p.settled).reduce((a, p) => a + p.total, 0);
	if (owed > 0.005) out.push('', `Still to pay: ${money(owed)}`);
	return out.join('\n');
}

// ---------------------------------------------------------------- image

type Theme = { bg: string; card: string; fg: string; dim: string; sep: string; accent: string };
const DARK: Theme = { bg: '#0f1012', card: '#17181b', fg: '#ececee', dim: '#a3a5ad', sep: 'rgba(236,236,238,0.1)', accent: '#f6c27d' };

/** Draws the share card on a canvas and returns a PNG blob. One person, or everyone when `person` is empty. */
export async function shareImage(m: ShareModel, person?: string): Promise<Blob> {
	const W = 640, S = 2, PAD = 32;
	const font = (w: number, px: number, mono = false) => `${w} ${px}px ${mono ? "'PW Mono', ui-monospace, monospace" : "Figtree, ui-sans-serif, system-ui, sans-serif"}`;
	const one = person && person !== 'You' ? personPart(m, person) : null;
	type Row = { h: number; draw: (c: CanvasRenderingContext2D, y: number) => void };
	const rows: Row[] = [];
	const T = DARK;
	const color = (n: string) => splitColor(n, m.order);
	const textW = (c: CanvasRenderingContext2D, s: string, f: string) => ((c.font = f), c.measureText(s).width);
	const ell = (c: CanvasRenderingContext2D, s: string, f: string, max: number) => {
		c.font = f;
		if (c.measureText(s).width <= max) return s;
		while (s.length > 1 && c.measureText(s + '…').width > max) s = s.slice(0, -1);
		return s + '…';
	};
	const pill = (c: CanvasRenderingContext2D, x: number, y: number, name: string, amt?: string) => {
		const label = (name === 'You' ? 'Me' : name.split(' ')[0]) + (amt ? ' ' + amt : '');
		const f = font(700, 12);
		const w = textW(c, label, f) + 18;
		c.fillStyle = color(name);
		c.beginPath();
		c.roundRect(x, y, w, 22, 11);
		c.fill();
		c.fillStyle = '#111';
		c.font = f;
		c.textBaseline = 'middle';
		c.fillText(label, x + 9, y + 11.5);
		return w;
	};

	// header
	rows.push({ h: 96, draw: (c, y) => {
		c.textBaseline = 'alphabetic';
		c.fillStyle = T.dim; c.font = font(600, 13); c.fillText(one ? `${nameOf(person!)}'s part` : m.people.every((p) => p.you) ? 'Bill' : 'Split bill', PAD, y + 28);
		c.fillStyle = T.fg; c.font = font(700, 26); c.fillText(ell(c, m.merchant, font(700, 26), W - PAD * 2 - 170), PAD, y + 62);
		c.fillStyle = T.dim; c.font = font(400, 14); c.fillText(m.date, PAD, y + 84);
		const big = one ? money(one.total) : money(m.paid);
		c.fillStyle = one ? T.accent : T.fg; c.font = font(700, 30); c.textAlign = 'right'; c.fillText(big, W - PAD, y + 62);
		c.fillStyle = T.dim; c.font = font(400, 12); c.fillText(one ? 'to pay' : 'paid', W - PAD, y + 84); c.textAlign = 'left';
	} });
	const rule = () => rows.push({ h: 17, draw: (c, y) => { c.strokeStyle = T.sep; c.setLineDash([4, 4]); c.beginPath(); c.moveTo(PAD, y + 8); c.lineTo(W - PAD, y + 8); c.stroke(); c.setLineDash([]); } });
	rule();

	// lines
	const lines = one ? one.lines.map((l) => ({ description: l.description, qty: l.qty, rate: l.rate, amount: l.of, n: l.n, shares: [{ name: person!, amount: l.amount, pct: 0 }] })) : m.lines;
	for (const l of lines) {
		// work out how many pill rows the names need
		const probe = document.createElement('canvas').getContext('2d')!;
		let x = PAD, rowsN = 1;
		for (const s of l.shares) {
			const w = textW(probe, (s.name === 'You' ? 'Me' : s.name.split(' ')[0]) + ' ' + money(s.amount), font(700, 12)) + 24;
			if (x + w > W - PAD) { rowsN++; x = PAD; }
			x += w;
		}
		const q = qtyOf(l);
		const h = 30 + (q ? 18 : 0) + (l.shares.length ? rowsN * 28 : 0) + 8;
		rows.push({ h, draw: (c, y) => {
			c.textBaseline = 'alphabetic';
			c.fillStyle = T.fg; c.font = font(600, 16); c.fillText(ell(c, l.description, font(600, 16), W - PAD * 2 - 130), PAD, y + 22);
			c.textAlign = 'right'; c.font = font(700, 15, true); c.fillStyle = one ? T.dim : T.fg; c.fillText(money(l.amount), W - PAD, y + 22);
			const n = (l as any).n ?? l.shares.length;
			if (n > 1) { const w = textW(c, money(l.amount), font(700, 15, true)); c.fillStyle = T.dim; c.font = font(500, 12); c.fillText(`÷ ${n} people`, W - PAD - w - 10, y + 22); }
			c.textAlign = 'left';
			if (q) { c.fillStyle = T.dim; c.font = font(500, 13, true); c.fillText(q, PAD, y + 40); }
			let px = PAD, py = y + 32 + (q ? 18 : 0);
			for (const s of l.shares) {
				const w = textW(c, (s.name === 'You' ? 'Me' : s.name.split(' ')[0]) + ' ' + money(s.amount), font(700, 12)) + 24;
				if (px + w > W - PAD) { px = PAD; py += 28; }
				px += pill(c, px, py, s.name, money(s.amount)) + 6;
			}
		} });
	}
	const extra = one ? one.extra : m.extras;
	if (Math.abs(extra) >= 0.01) {
		const parts = one ? one.extraParts : m.extrasParts;
		rows.push({ h: 34 + parts.length * 20, draw: (c, y) => {
			c.textBaseline = 'alphabetic';
			c.fillStyle = T.dim; c.font = font(500, 15);
			c.fillText((extra < 0 ? 'Discount' : 'Tax and charges') + (!m.byItem || m.sharing.length < 2 ? '' : m.taxByItems ? ' · by what each had' : ` · ÷ ${m.sharing.length} people`), PAD, y + 22);
			c.textAlign = 'right'; c.font = font(700, 15, true); c.fillText(money(extra), W - PAD, y + 22); c.textAlign = 'left';
			parts.forEach((p, i) => {
				c.font = font(400, 12); c.fillText(p.label, PAD + 12, y + 42 + i * 20);
				c.textAlign = 'right'; c.font = font(400, 12, true); c.fillText(money(p.amount), W - PAD, y + 42 + i * 20); c.textAlign = 'left';
			});
		} });
	}
	if (one?.adjust) rows.push({ h: 34, draw: (c, y) => {
		c.textBaseline = 'alphabetic'; c.fillStyle = T.dim; c.font = font(500, 15); c.fillText(one.adjustLabel, PAD, y + 22);
		c.textAlign = 'right'; c.font = font(700, 15, true); c.fillText(money(one.adjust), W - PAD, y + 22); c.textAlign = 'left';
	} });
	rule();

	// totals per person
	const ppl = one ? m.people.filter((p) => p.name === person) : m.people.every((p) => p.you) ? [] : m.people;
	for (const p of ppl) {
		rows.push({ h: 38, draw: (c, y) => {
			c.fillStyle = color(p.name);
			c.beginPath(); c.arc(PAD + 13, y + 19, 13, 0, Math.PI * 2); c.fill();
			const ini = p.name === 'You' ? 'Me' : p.name.split(/\s+/).filter(Boolean).slice(0, 2).map((w) => w[0]).join('').toUpperCase();
			c.fillStyle = '#111'; c.font = font(800, 10); c.textAlign = 'center'; c.textBaseline = 'middle'; c.fillText(ini, PAD + 13, y + 19.5);
			c.textAlign = 'left'; c.fillStyle = T.fg; c.font = font(600, 16); c.fillText(ell(c, nameOf(p.name), font(600, 16), W - PAD * 2 - 220), PAD + 36, y + 19.5);
			c.textAlign = 'right';
			c.fillStyle = p.settled ? '#5cc26e' : T.fg; c.font = font(700, 17, true); c.fillText(money(p.total), W - PAD, y + 19.5);
			if (!p.you) { const w = textW(c, money(p.total), font(700, 17, true)); c.fillStyle = p.settled ? '#5cc26e' : T.dim; c.font = font(400, 12); c.fillText(p.settled ? 'paid ✓' : 'to pay', W - PAD - w - 10, y + 20); }
			c.textAlign = 'left';
		} });
	}
	rows.push({ h: 40, draw: (c, y) => { c.fillStyle = T.dim; c.font = font(400, 11); c.textBaseline = 'alphabetic'; c.fillText(m.people.every((p) => p.you) ? 'Shared from pennywise' : 'Split with pennywise', PAD, y + 28); } });

	const H = rows.reduce((a, r) => a + r.h, 0) + 24;
	const cv = document.createElement('canvas');
	cv.width = W * S; cv.height = H * S;
	const c = cv.getContext('2d')!;
	c.scale(S, S);
	c.fillStyle = T.bg; c.fillRect(0, 0, W, H);
	c.fillStyle = T.card; c.beginPath(); c.roundRect(12, 12, W - 24, H - 24, 20); c.fill();
	try { await document.fonts?.ready; } catch { /* fonts optional */ }
	let y = 12;
	for (const r of rows) { r.draw(c, y); y += r.h; }
	return await new Promise<Blob>((ok, bad) => cv.toBlob((b) => (b ? ok(b) : bad(new Error('no image'))), 'image/png'));
}
