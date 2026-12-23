// Bill rows as the widget types them (item, qty, price), and the txdb
// commands that turn one version of a bill into another.

export type BillRow = { line?: number; d: string; q: string; p: string };
export type HeaderFields = { merchant: string; date: string; total: string };

/** Postel: "1.5k", "2l", "1,200", "₹ 60" → a number; "" or junk → null. */
export function parseAmount(text: string): number | null {
	const t = String(text ?? '').trim().toLowerCase().replace(/[₹,\s]/g, '').replace(/^rs\.?/, '');
	if (!t) return null;
	const m = /^(-?\d*\.?\d+)(k|l|lac|lakh|cr|crore)?$/.exec(t);
	if (!m) return null;
	const mult: Record<string, number> = { k: 1e3, l: 1e5, lac: 1e5, lakh: 1e5, cr: 1e7, crore: 1e7 };
	const n = Number(m[1]) * (m[2] ? mult[m[2]] : 1);
	return Number.isFinite(n) ? Math.round(n * 100) / 100 : null;
}

const clean = (s: string) => String(s ?? '').trim().replace(/\s+/g, ' ');

/** Rows with a name, as `name | qty | price` lines for `txdb note-bill`. */
export function billLines(rows: BillRow[]): string {
	const out: string[] = [];
	for (const r of rows) {
		const d = clean(String(r.d ?? '').replace(/\|/g, ' '));
		if (!d) continue;
		const q = parseAmount(r.q);
		const p = parseAmount(r.p);
		out.push(`${d} | ${q ?? ''} | ${p ?? ''}`);
	}
	return out.join('\n');
}

/** Sum of the prices of the rows that have a name. */
export function billSum(rows: BillRow[]): number {
	return Math.round(rows.reduce((s, r) => s + (clean(r.d) ? (parseAmount(r.p) ?? 0) : 0), 0) * 100) / 100;
}

/** At least one row has a name. */
export const billValid = (rows: BillRow[]) => rows.some((r) => clean(r.d) !== '');

const num = (v: unknown) => (v === null || v === undefined || v === '' ? '' : String(v));

/** Receipt items (from the snapshot) as editor rows. */
export function rowsFromItems(items: { line: number; description?: string; qty?: number | null; amount?: number | null }[]): BillRow[] {
	return (items ?? []).map((it) => ({ line: it.line, d: it.description ?? '', q: num(it.qty), p: num(it.amount) }));
}

/** The txdb commands that turn `before` into `after`: edits, then adds,
 *  then deletes (highest line first, so line numbers stay valid), then
 *  header fields, then a recalculation. */
export function receiptCommands(
	rid: string,
	before: BillRow[],
	after: BillRow[],
	headBefore: HeaderFields,
	headAfter: HeaderFields
): string[][] {
	const cmds: string[][] = [];
	const old = new Map(before.filter((r) => r.line != null).map((r) => [r.line!, r]));
	const kept = new Set<number>();
	for (const r of after) {
		const name = clean(r.d);
		if (r.line != null && old.has(r.line)) {
			if (!name) continue;
			kept.add(r.line);
			const o = old.get(r.line)!;
			if (name !== clean(o.d)) cmds.push(['receipt-edit-item', rid, String(r.line), 'description', name]);
			const q = parseAmount(r.q), oq = parseAmount(o.q);
			if (q !== oq) cmds.push(['receipt-edit-item', rid, String(r.line), 'qty', q == null ? '' : String(q)]);
			const p = parseAmount(r.p), op = parseAmount(o.p);
			if (p !== op) cmds.push(['receipt-edit-item', rid, String(r.line), 'amount', p == null ? '' : String(p)]);
		}
	}
	for (const r of after) {
		const name = clean(String(r.d ?? '').replace(/\|/g, ' '));
		if ((r.line == null || !old.has(r.line)) && name) {
			const q = parseAmount(r.q), p = parseAmount(r.p);
			cmds.push(['receipt-add-item', rid, name, q == null ? '' : String(q), '', '', p == null ? '' : String(p), '']);
		}
	}
	const gone = [...old.keys()].filter((l) => !kept.has(l)).sort((a, b) => b - a);
	for (const l of gone) cmds.push(['receipt-delete-item', rid, String(l)]);
	if (clean(headAfter.merchant) !== clean(headBefore.merchant)) cmds.push(['receipt-edit', rid, 'merchant', clean(headAfter.merchant)]);
	if (clean(headAfter.date) !== clean(headBefore.date)) cmds.push(['receipt-edit', rid, 'date', clean(headAfter.date)]);
	const t = parseAmount(headAfter.total), ot = parseAmount(headBefore.total);
	if (t !== ot && t != null) cmds.push(['receipt-edit', rid, 'total', String(t)]);
	if (cmds.length) cmds.push(['receipt-recalc', rid, 'verify']);
	return cmds;
}

// ---- the whole bill, line by line (BillSlip) ---------------------------

export type SlipLine = { label: string; amount: number | null; kind: 'sub' | 'fee' | 'discount' | 'tax' | 'round'; note?: string; workedOut?: boolean };

const m2 = (x: number) => Math.round(x * 100) / 100;

/** Every line under the items, in bill order, and the gap between what the
 *  bill says was paid and what the lines add up to (same rule as the
 *  widget's receiptParts: tax counts unless the item prices already hold
 *  it). Lines that pennywise worked out (receipt.workedOut) are marked. */
export function slipLines(r: any): {
	lines: SlipLine[];
	computed: number;
	printed: number | null;
	gap: number | null;
	taxIncluded: boolean;
	/** The item prices already hold the discount: it is shown, not taken off again. */
	discountIncluded: boolean;
	ok: boolean;
	/** The tax lines cannot be right as read: IGST with CGST/SGST in one
	 *  slab, or more tax than half the bill. Shown as a hint, not fixed. */
	taxDoubtful: boolean;
	/** No item lines and nothing else under them: a total only. */
	empty: boolean;
	/** How far the parts may be from the printed total and still count as adding up. */
	tol: number;
} {
	const items = r.items ?? [];
	const itemsSum = m2(items.reduce((s: number, it: any) => s + (Number(it.amount) || 0), 0));
	const worked = new Set((r.workedOut ?? []).map((w: any) => w.kind));
	const discount = Math.abs(Number(r.discount) || 0);
	const roundOff = Number(r.roundOff) || 0;
	const fees = (r.fees ?? []).filter((f: any) => f.waived || Number(f.amount));
	const feeSum = fees.reduce((s: number, f: any) => s + (f.waived ? 0 : Number(f.amount) || 0), 0);
	const slabs = (r.taxes ?? []).filter((t: any) => t.cgst || t.sgst || t.igst || t.cess);
	const tax = slabs.length
		? slabs.reduce((s: number, t: any) => s + (t.cgst || 0) + (t.sgst || 0) + (t.igst || 0) + (t.cess || 0), 0)
		: Number(r.tax) || 0;
	const base = r.subtotal != null && items.length === 0 ? Number(r.subtotal) : itemsSum;
	const printed = r.printedTotal != null ? Number(r.printedTotal) : r.total != null ? Number(r.total) : null;
	const tol = Math.max(1, Math.abs(roundOff) + 0.5);
	let computed = m2(base - discount + feeSum + tax + roundOff);
	let taxIncluded = false;
	if (printed != null && tax > 0 && Math.abs(computed - printed) > tol && Math.abs(computed - tax - printed) <= tol) {
		computed = m2(computed - tax);
		taxIncluded = true;
	}
	// The same for a discount (savings on MRP): the prices reach the total without it.
	let discountIncluded = false;
	if (printed != null && discount && items.length && Math.abs(computed - printed) > tol) {
		const without = [m2(computed + discount), m2(computed + discount - tax)];
		const at = without.findIndex((v) => Math.abs(v - printed) <= tol);
		if (at >= 0) {
			computed = without[at];
			taxIncluded = at === 1 && tax > 0;
			discountIncluded = true;
		}
	}
	const lines: SlipLine[] = [];
	const extras = discount || fees.length || tax || roundOff;
	// With no item lines the base is the bill's own subtotal (QA R1-3).
	if (extras && items.length) lines.push({ label: 'Items', amount: itemsSum, kind: 'sub' });
	else if (extras && r.subtotal != null) lines.push({ label: 'Subtotal', amount: base, kind: 'sub' });
	if (discount) lines.push({ label: 'Discount', amount: -discount, kind: 'discount', note: discountIncluded ? 'in prices' : undefined, workedOut: worked.has('discount') });
	for (const f of fees)
		lines.push({ label: f.label || 'Charge', amount: f.waived ? 0 : Number(f.amount), kind: 'fee', note: f.waived ? 'free' : undefined, workedOut: worked.has(`fee:${f.line}`) });
	if (slabs.length) {
		for (const t of slabs) {
			// No rate on the bill: no "0%" label (QA R1-4).
			const rate = Number(t.rate) > 0 ? Number(t.rate) : 0;
			const pct = (x: number) => (rate ? ` ${m2(x)}%` : '');
			const w = worked.has(`tax:${Math.round(rate * 100)}`);
			const note = taxIncluded ? 'in prices' : undefined;
			if (t.cgst) lines.push({ label: `CGST${pct(rate / 2)}`, amount: t.cgst, kind: 'tax', note, workedOut: w });
			if (t.sgst) lines.push({ label: `SGST${pct(rate / 2)}`, amount: t.sgst, kind: 'tax', note, workedOut: w });
			if (t.igst) lines.push({ label: `IGST${pct(rate)}`, amount: t.igst, kind: 'tax', note, workedOut: w });
			if (t.cess) lines.push({ label: 'Cess', amount: t.cess, kind: 'tax', note, workedOut: w });
		}
	} else if (tax) lines.push({ label: 'GST', amount: tax, kind: 'tax', note: taxIncluded ? 'in prices' : undefined });
	if (roundOff) lines.push({ label: 'Round off', amount: roundOff, kind: 'round', workedOut: worked.has('round_off') });
	const gap = printed == null ? null : m2(printed - computed);
	const mixed = slabs.some((t: any) => t.igst && (t.cgst || t.sgst));
	const bill = printed ?? computed;
	const taxDoubtful = mixed || (tax > 0 && bill > 0 && tax > bill / 2);
	const empty = items.length === 0 && lines.length === 0;
	return { lines, computed, printed, gap, taxIncluded, discountIncluded, ok: gap == null || Math.abs(gap) < 0.01, taxDoubtful, empty, tol };
}

/** The reader's notes on a receipt in plain words (QA R2-8). A note the
 *  page already shows another way is left out: "no grand total" once a
 *  total is filled in, and the "parts add to" sums once the slip shows
 *  its own gap line. */
export function receiptNotes(r: any, slipShown: boolean): string[] {
	const out: string[] = [];
	for (const raw of r.warnings ?? []) {
		const w = String(raw).trim();
		if (!w) continue;
		if (/^no grand total could be read/i.test(w)) {
			if (r.total == null) out.push('No total could be read. Tap the total to type it.');
		} else if (/^(parts|items) add (up )?to /i.test(w)) {
			if (!slipShown) out.push('The lines do not add up to the total.');
		} else if (/totals agree/i.test(w)) out.push('The totals printed on the bill do not agree. Check the total.');
		else if (/no line was labelled a total/i.test(w)) out.push('No line says Total, so the largest amount is used. Check it.');
		else if (/LLM|ollama/i.test(w)) out.push('The local reader did not answer, so some fields may be missing.');
		else if (/no date/i.test(w)) out.push("No date on the bill, so the photo's time is used.");
		else out.push(w[0].toUpperCase() + w.slice(1) + (/[.!?]$/.test(w) ? '' : '.'));
	}
	return [...new Set(out)];
}

/** Rows ready to save: a row with a price but no name is called "Item"; empty rows go. */
export function namedRows(rows: BillRow[]): BillRow[] {
	return rows.filter((r) => r.d.trim() || r.p.trim()).map((r) => ({ ...r, d: r.d.trim() || 'Item' }));
}

/** The items to store: numbers read with parseAmount, every new row a fresh line number (never a duplicate). */
export function itemsFromRows(rows: BillRow[]): { line: number; description: string; qty: number | null; amount: number | null }[] {
	const named = namedRows(rows);
	let next = Math.max(999, ...rows.map((r) => r.line ?? 0));
	return named.map((r) => ({
		line: r.line ?? ++next,
		description: r.d.trim(),
		qty: r.q === '' ? null : parseAmount(r.q),
		amount: r.p === '' ? null : parseAmount(r.p)
	}));
}

/** The quiet line under the printed total (the widget's receiptCheckLine). */
export function checkLine(s: ReturnType<typeof slipLines>, sym = '₹'): { text: string; ok: boolean } {
	const f = (n: number) => sym + Math.abs(n).toFixed(2);
	if (s.printed == null || s.gap == null) return { text: 'No total printed on the bill', ok: false };
	if (Math.abs(s.gap) <= s.tol) return { text: `Parts add to ${f(s.computed)}` + (s.gap !== 0 ? ` · round off ${f(s.gap)}` : ''), ok: true };
	if (s.gap > 0) return { text: `${f(s.gap)} not explained: add a charge or a tax`, ok: false };
	return { text: `Parts add to ${f(s.computed)}, ${f(s.gap)} more than the bill says`, ok: false };
}

/** The bill as it would be with the editor's rows and header: what the
 *  receipt shows while typing, so every total follows the numbers at once.
 *  Discount, charges, tax and round off stay as the bill has them. */
export function draftReceipt(receipt: any, rows: BillRow[], head: HeaderFields): any {
	const items = rows
		.filter((r) => clean(r.d) !== '')
		.map((r, i) => ({ line: r.line ?? 1000 + i, description: clean(r.d), qty: parseAmount(r.q), amount: parseAmount(r.p), rate: null }));
	const total = parseAmount(head.total);
	return {
		...receipt,
		items,
		merchant: head.merchant,
		date: head.date,
		total: total ?? receipt.total,
		printedTotal: total ?? receipt.printedTotal ?? null
	};
}
