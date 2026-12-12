// A bill while the model writes it (build step 15, live view). The reader
// streams its JSON reply; these turn the text so far into a bill so far.
// parsePartialJson and the field order are copied from the first Pennywise
// (web/src/lib/receipts/scan-stream.ts), which stays unchanged.

/** The bill fields in the order the reader's prompt asks for them. */
const FIELDS = ['merchant', 'platform', 'order_id', 'printed_date', 'printed_time', 'items', 'item_total', 'charges', 'discount', 'tax_total', 'taxes', 'round_off', 'total', 'payment_method', 'saved', 'tax_mode', 'is_cart'];

/** Parses JSON that may be cut off: closes open strings and brackets, and
 *  drops a last value that is not complete yet. Null when nothing parses. */
export function parsePartialJson(text: string): any | null {
	const t = text.trim();
	if (!t) return null;
	const stack: string[] = [];
	// Places where the text can be cut and closed: after a comma (cut before
	// it) or just inside a new bracket, with the brackets open there.
	const cuts: { at: number; stack: string[] }[] = [];
	let inStr = false;
	let esc = false;
	for (let i = 0; i < t.length; i++) {
		const c = t[i];
		if (inStr) {
			if (esc) esc = false;
			else if (c === '\\') esc = true;
			else if (c === '"') inStr = false;
			continue;
		}
		if (c === '"') inStr = true;
		else if (c === '{' || c === '[') {
			stack.push(c === '{' ? '}' : ']');
			cuts.push({ at: i + 1, stack: [...stack] });
		} else if (c === '}' || c === ']') stack.pop();
		else if (c === ',') cuts.push({ at: i, stack: [...stack] });
	}
	const close = (s: string[]) => s.slice().reverse().join('');
	const tries = [t + (inStr ? (esc ? '\\"' : '"') : '') + close(stack)];
	for (let k = cuts.length - 1; k >= 0; k--) tries.push(t.slice(0, cuts[k].at) + close(cuts[k].stack));
	for (const s of tries) {
		try {
			return JSON.parse(s);
		} catch {
			/* try a shorter cut */
		}
	}
	return null;
}

export type LiveItem = { description: string; qty: number | null; amount: number | null };
export type LiveBill = {
	merchant: string;
	date: string;
	invoice: string;
	items: LiveItem[];
	subtotal: number | null;
	discount: number | null;
	tax: number | null;
	roundOff: number | null;
	total: number | null;
};

const num = (v: unknown) => (v == null || v === '' || !Number.isFinite(Number(v)) ? null : Number(v));

/** The bill so far, from the model's text so far (null before its first field). */
// eslint-disable-next-line @typescript-eslint/no-explicit-any
export function liveBill(text: string): LiveBill | null {
	const start = text.indexOf('{');
	if (start < 0) return null;
	const o = parsePartialJson(text.slice(start));
	if (!o || typeof o !== 'object') return null;
	return {
		merchant: typeof o.merchant === 'string' ? o.merchant : '',
		date: typeof o.printed_date === 'string' ? o.printed_date : '',
		invoice: typeof o.order_id === 'string' ? o.order_id : '',
		items: (Array.isArray(o.items) ? o.items : [])
			// eslint-disable-next-line @typescript-eslint/no-explicit-any
			.filter((it: any) => it && typeof it === 'object')
			// eslint-disable-next-line @typescript-eslint/no-explicit-any
			.map((it: any) => ({ description: String(it.description ?? ''), qty: num(it.qty), amount: num(it.amount) })),
		subtotal: num(o.item_total),
		discount: num(o.discount),
		tax: num(o.tax_total),
		roundOff: num(o.round_off),
		total: num(o.total)
	};
}

/** How far the reply has got: 0..1 by the last field it has started. */
export function progressOf(text: string): number {
	let last = -1;
	for (let i = 0; i < FIELDS.length; i++) if (text.includes(`"${FIELDS[i]}"`)) last = i;
	return last < 0 ? 0.02 : Math.min(0.98, (last + 1) / FIELDS.length);
}
