// One hand edit of a bill, as the smallest change to its stored details. The
// screen sends what the user did (an op); this works out the new details from
// the stored ones, so everything a screen does not show (unit, HSN, struck
// price) stays. Pure: the write and the optimistic screen use the same result.

/* eslint-disable @typescript-eslint/no-explicit-any */
type Any = any;

import { billRows, kindBlocks, netPay } from '../p2/snapshot.ts';
import { slipLines } from './bill-lines.ts';

export type TaxKey = 'cgst' | 'sgst' | 'igst' | 'cess';
export type ItemField = 'description' | 'qty' | 'rate' | 'amount' | 'gst_rate' | 'original';
export type HeadField = 'merchant' | 'date' | 'total' | 'time' | 'platform' | 'order_id' | 'invoice_no' | 'payment_method' | 'subtotal' | 'discount' | 'round_off';

export type BillOp =
	| { op: 'head'; field: HeadField; value: string | number | null }
	| { op: 'item'; line: number; field: ItemField; value: string | number | null }
	| { op: 'item-add'; description: string; qty?: number | null; amount?: number | null }
	| { op: 'item-remove'; line: number }
	| { op: 'fee'; index: number; field: 'label' | 'amount' | 'waived'; value: string | number | boolean | null }
	| { op: 'fee-add'; label: string; amount: number; waived?: boolean }
	| { op: 'fee-remove'; index: number }
	| { op: 'tax'; rate: number; key: TaxKey; value: number | null }
	| { op: 'tax-add'; rate: number; cgst?: number; sgst?: number; igst?: number }
	/** Fields of a kind's own block, as they are stored (receipts/kinds.ts). */
	| { op: 'block'; block: 'upi' | 'salary' | 'ticket' | 'trip' | 'fuel'; set: Record<string, unknown> }
	| { op: 'recalc' }
	| { op: 'use-computed' };

export type BillHead = { merchant: string; date: string; total: number | null };
/** The arguments of one `bill.edit`: only the changed parts. */
export type BillPatch = { merchant?: string; date?: string; total?: number; tax_total?: number; details?: Any };

const r2 = (n: number) => Math.round(n * 100) / 100;
const num = (v: unknown): number | null => (v === null || v === undefined || v === '' || !Number.isFinite(Number(v)) ? null : Number(v));
const TAX_KEYS: TaxKey[] = ['cgst', 'sgst', 'igst', 'cess'];

/** A bill as the sums (slipLines) want it, straight from its stored details. */
export function receiptOf(details: Any, head: BillHead): Any {
	return { ...head, ...billRows({}, details ?? {}, (m) => m / 100), tax: num(details?.tax) ?? undefined };
}

const taxSum = (d: Any) => r2((d.taxes ?? []).reduce((a: number, t: Any) => a + TAX_KEYS.reduce((x, k) => x + (num(t[k]) ?? 0), 0), 0) || (num(d.tax) ?? 0));

/** The reader's notes about sums that no longer hold, dropped once the bill adds up. */
const isSumNote = (w: unknown) => /add (up )?to |totals agree|not the total/i.test(String(w));

/** How much more than quantity × rate a line costs. On many bills the rate is
 *  before GST and the amount has it inside (1 × 46.61 = 48.94 at 5%); a change of
 *  the quantity must not lose that. Weighed items are off by less than half a
 *  percent: that is rounding. Same rule as the widget's receiptLineFactor. */
export function lineFactor(it: Any): number {
	const [q, r, a] = [num(it?.qty) ?? 1, num(it?.rate), num(it?.amount)];
	if (r === null || a === null || !(q * r > 0)) return 1;
	const f = a / (q * r);
	return f > 1.005 && f < 1.5 ? f : 1;
}

/** The struck price after a change of quantity. A count prints it for the whole
 *  line, a weighed item prints it for one kilo (`itemDiscount` reads it so). */
function originalFor(original: number, was: number, now: number): number {
	const one = Number.isInteger(was) ? original / was : original;
	return r2(Number.isInteger(now) ? one * now : one);
}

function setItem(it: Any, field: ItemField, value: string | number | null): Any {
	const out = { ...it };
	if (field === 'description') {
		out.description = String(value ?? '').trim() || 'Item';
		delete out.name;
		return out;
	}
	const n = num(value);
	if (n === null) delete out[field];
	else out[field] = n;
	const qty = num(out.qty) ?? 1;
	if ((field === 'qty' || field === 'rate') && n !== null) {
		// Quantity or rate leads the amount. With no rate on the bill, the old amount gives it.
		const oldQty = num(it.qty) || 1;
		const rate = field === 'rate' ? n : (num(it.rate) ?? (num(it.amount) !== null ? num(it.amount)! / oldQty : null));
		if (rate !== null) {
			out.rate = r2(rate);
			out.amount = r2(rate * qty * lineFactor(it));
		}
		if (field === 'qty' && num(it.original) !== null && qty > 0) out.original = originalFor(num(it.original)!, oldQty, qty);
	}
	// An amount typed by hand leads the rate, so the line agrees with itself.
	if (field === 'amount' && n !== null && num(it.rate) !== null && qty > 0) out.rate = r2(n / qty / lineFactor(it));
	return out;
}

/** Remove one item (0-based) and move everything that is stored by line number with it. */
function removeItem(d: Any, i: number, hasPhoto: (line: number) => boolean): Any {
	const out: Any = {};
	// Product photos are stored by the line they were cut for: remember which one each item has.
	out.items = d.items
		.map((it: Any, k: number) => (k > i || it.photo_line !== undefined ? { ...it, photo_line: it.photo_line ?? (hasPhoto(k) ? k : -1) } : it))
		.filter((_: Any, k: number) => k !== i);
	if (Array.isArray(d.assign)) {
		out.assign = d.assign.filter((p: Any) => Number(p.line) !== i).map((p: Any) => (Number(p.line) > i ? { ...p, line: Number(p.line) - 1 } : p));
	}
	return out;
}

const itemsSum = (d: Any) => (d?.items ?? []).reduce((a: number, it: Any) => a + (num(it.amount) ?? 0), 0);

/** What `ops` change on a bill. `null`: nothing changes. With `follow`, the total
 *  moves with the items, as long as the bill added up before (a bill that is linked
 *  to its payment has a known total, so nothing follows there). */
export function billPatch(details: Any, head: BillHead, ops: BillOp[], hasPhoto: (line: number) => boolean = () => false, follow = false): BillPatch | null {
	const d: Any = { ...(details ?? {}) };
	d.items = [...(d.items ?? [])];
	const touched = new Set<string>();
	const h: BillPatch = {};
	const now = (): BillHead => ({ merchant: h.merchant ?? head.merchant, date: h.date ?? head.date, total: h.total ?? head.total });
	const put = (k: string, v: Any) => {
		d[k] = v;
		touched.add(k);
	};
	const setTotal = (n: number) => {
		h.total = r2(n);
		// An imported bill keeps its printed total apart: the typed one wins there too.
		if (d.printed_total != null) put('printed_total', h.total);
	};

	for (const o of ops) {
		switch (o.op) {
			case 'head': {
				if (o.field === 'merchant') h.merchant = String(o.value ?? '').trim();
				else if (o.field === 'date') {
					if (o.value) h.date = String(o.value);
				} else if (o.field === 'total') {
					const n = num(o.value);
					if (n !== null && n >= 0) setTotal(n);
				} else if (o.field === 'round_off') {
					// Older bills say roundOff, and the server reads that one first.
					if ('roundOff' in d) put('roundOff', num(o.value));
					put('round_off', num(o.value));
				} else if (o.field === 'discount') put('discount', num(o.value) === null ? null : Math.abs(num(o.value)!));
				else if (o.field === 'subtotal') put('subtotal', num(o.value));
				else put(o.field, String(o.value ?? '').trim() || null);
				break;
			}
			case 'item': {
				const i = o.line - 1;
				if (!d.items[i]) break;
				put('items', d.items.map((it: Any, k: number) => (k === i ? setItem(it, o.field, o.value) : it)));
				break;
			}
			case 'item-add':
				put('items', [
					...d.items,
					{
						description: o.description.trim() || 'Item',
						...(o.qty != null ? { qty: o.qty } : {}),
						...(o.amount != null ? { amount: o.amount, rate: r2(o.amount / (o.qty || 1)) } : {}),
						...(d.items.some((x: Any) => x.photo_line !== undefined) ? { photo_line: -1 } : {})
					}
				]);
				break;
			case 'item-remove': {
				const i = o.line - 1;
				if (!d.items[i]) break;
				for (const [k, v] of Object.entries(removeItem(d, i, hasPhoto))) put(k, v);
				break;
			}
			case 'fee':
				put(
					'fees',
					(d.fees ?? []).map((f: Any, k: number) => {
						if (k !== o.index) return f;
						if (o.field === 'waived') return { ...f, waived: !!o.value, ...(o.value && f.original == null && num(f.amount) ? { original: num(f.amount) } : {}), ...(!o.value && !num(f.amount) && num(f.original) ? { amount: num(f.original) } : {}) };
						if (o.field === 'label') return { ...f, label: String(o.value ?? '').trim() || 'Charge' };
						return { ...f, amount: num(o.value) ?? 0, waived: false };
					})
				);
				break;
			case 'fee-add':
				put('fees', [...(d.fees ?? []), { label: o.label.trim() || 'Charge', amount: o.waived ? 0 : o.amount, ...(o.waived ? { waived: true, ...(o.amount ? { original: o.amount } : {}) } : {}) }]);
				break;
			case 'fee-remove':
				put('fees', (d.fees ?? []).filter((_: Any, k: number) => k !== o.index));
				break;
			case 'tax': {
				let done = false;
				const taxes = (d.taxes ?? []).map((t: Any) => {
					if (done || (num(t.rate) ?? 0) !== o.rate || !num(t[o.key])) return t;
					done = true;
					const next = { ...t };
					if (num(o.value)) next[o.key] = num(o.value);
					else delete next[o.key];
					return next;
				});
				if (done) put('taxes', taxes.filter((t: Any) => TAX_KEYS.some((k) => num(t[k]))));
				// A bill with one plain "GST" line and no slabs.
				else if (!(d.taxes ?? []).length) put('tax', num(o.value));
				h.tax_total = taxSum(d);
				break;
			}
			case 'tax-add': {
				const slab: Any = { rate: o.rate };
				for (const k of ['cgst', 'sgst', 'igst'] as const) if (o[k]) slab[k] = o[k];
				put('taxes', [...(d.taxes ?? []), slab]);
				h.tax_total = taxSum(d);
				break;
			}
			case 'block': {
				const b = { ...(d[o.block] ?? {}), ...o.set };
				put(o.block, b);
				// What the list and the link go by follows the block.
				if (o.block === 'ticket' && 'fare' in o.set && num(b.fare) !== null) setTotal(b.fare / 100);
				if (o.block === 'upi') {
					if ('amount' in o.set && num(b.amount) !== null) setTotal(b.amount / 100);
					const total = now().total;
					put('items', b.remark && b.remark_is === 'item' ? [{ description: b.remark, ...(total !== null ? { amount: total } : {}) }] : []);
				}
				break;
			}
			case 'recalc': {
				const items = d.items.map((it: Any) => {
					const q = num(it.qty) ?? 1;
					if (num(it.amount) === null && num(it.rate) !== null) return { ...it, amount: r2(num(it.rate)! * q) };
					if (num(it.amount) !== null && num(it.rate) !== null && q > 0 && lineFactor(it) === 1 && Math.abs(num(it.rate)! * q - num(it.amount)!) > 0.05) return { ...it, rate: r2(num(it.amount)! / q) };
					return it;
				});
				if (JSON.stringify(items) !== JSON.stringify(d.items)) put('items', items);
				break;
			}
			case 'use-computed':
				setTotal(slipLines({ ...receiptOf(d, now()), total: null, printedTotal: null }).computed);
				break;
		}
	}
	if (follow && touched.has('items') && h.total === undefined && head.total !== null) {
		const before = slipLines(receiptOf(details, head));
		const moved = r2(itemsSum(d) - itemsSum(details));
		if (moved && !before.empty && Math.abs(before.gap ?? Infinity) <= before.tol && head.total + moved >= 0) setTotal(head.total + moved);
	}
	if (Array.isArray(d.warnings) && d.warnings.some(isSumNote)) {
		const s = slipLines(receiptOf(d, now()));
		if (s.gap != null && Math.abs(s.gap) <= s.tol) put('warnings', d.warnings.filter((w: unknown) => !isSumNote(w)));
	}
	if (touched.size) h.details = Object.fromEntries([...touched].map((k) => [k, d[k]]));
	return Object.keys(h).length ? h : null;
}

/** The receipt on screen after `patch`, before the server's own copy arrives. */
export function patchedReceipt(receipt: Any, patch: BillPatch): Any {
	const details = { ...(receipt.details ?? {}), ...(patch.details ?? {}) };
	const rows = billRows({}, details, (m) => m / 100);
	const old: Any[] = receipt.items ?? [];
	return {
		...receipt,
		...(patch.merchant !== undefined ? { merchant: patch.merchant } : {}),
		...(patch.date !== undefined ? { date: patch.date } : {}),
		...(patch.total !== undefined ? { total: patch.total } : {}),
		...(patch.tax_total !== undefined ? { taxTotal: patch.tax_total } : {}),
		...rows,
		...kindBlocks(details),
		...(details.kind === 'salary' ? { total: netPay(details) } : {}),
		items: rows.items.map((x: Any) => ({ ...x, photo: x.photoLine != null ? x.photoLine > 0 : !!old[x.line - 1]?.photo })),
		tax: num(details.tax) ?? undefined,
		time: details.time ?? '',
		platform: details.platform ?? '',
		orderId: details.order_id ?? '',
		invoiceNo: details.invoice_no ?? '',
		paymentMethod: details.payment_method ?? '',
		warnings: details.warnings ?? [],
		details
	};
}
