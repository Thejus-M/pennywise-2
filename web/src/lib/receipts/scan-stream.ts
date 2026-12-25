// The receipt reader's live scan output, as the bill machine shows it.
// The server sends one piece per line: "$ cmd", "@@{json}" progress events,
// "--- photo ---" headers, "Calling <model> ...", then the model's JSON reply
// token by token, then a results summary. This turns those pieces into one
// state per photo, with the bill read so far.

export type ScanStage = 'waiting' | 'reading' | 'model' | 'done' | 'failed';
export type ScanPhoto = {
	name: string;
	stage: ScanStage;
	/** The model's reply text so far (JSON, maybe cut off). */
	text: string;
	/** The bill read so far, from `text` (null until the first field). */
	bill: any | null;
	/** 0..1: how far the reply has got through the bill's fields. */
	progress: number;
	error?: string;
	merchant?: string;
	total?: number | null;
};
export type ScanState = { photos: ScanPhoto[]; log: string[]; current: ScanPhoto | null };

/** The bill fields in the order the prompt asks for them (src/llm.py). */
const FIELDS = ['merchant', 'platform', 'order_id', 'printed_date', 'printed_time', 'items', 'item_total', 'charges', 'discount', 'tax_total', 'taxes', 'round_off', 'total', 'payment_method', 'saved', 'tax_mode', 'is_cart'];

/** A note from the reader inside the reply ("[gemma gave …; asking once more]"). */
const isNote = (p: string) => /^\[[A-Za-z][^\]]{8,}\]$/.test(p.trim());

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

/** The model's bill in the shape BillSlip reads. */
export function billFromReply(o: any, id: string): any {
	const num = (v: any) => (v == null || v === '' || !Number.isFinite(Number(v)) ? null : Number(v));
	return {
		id,
		merchant: typeof o?.merchant === 'string' ? o.merchant : '',
		date: typeof o?.printed_date === 'string' && /^\d{4}-\d{2}-\d{2}$/.test(o.printed_date) ? o.printed_date : '',
		platform: typeof o?.platform === 'string' ? o.platform : '',
		invoiceNo: typeof o?.order_id === 'string' ? o.order_id : '',
		items: (Array.isArray(o?.items) ? o.items : [])
			.filter((it: any) => it && typeof it === 'object')
			.map((it: any) => ({ description: String(it.description ?? ''), qty: num(it.qty), rate: num(it.rate), amount: num(it.amount) })),
		fees: (Array.isArray(o?.charges) ? o.charges : []).filter((f: any) => f && typeof f === 'object').map((f: any, i: number) => ({ line: i, label: f.label, amount: num(f.amount), waived: !!f.waived })),
		discount: num(o?.discount),
		tax: num(o?.tax_total),
		roundOff: num(o?.round_off),
		subtotal: num(o?.item_total),
		total: num(o?.total),
		paymentMethod: typeof o?.payment_method === 'string' ? o.payment_method : '',
		saved: num(o?.saved)
	};
}

/** How far the reply has got: the last bill field it has started. */
function progressOf(text: string): number {
	let last = -1;
	for (let i = 0; i < FIELDS.length; i++) if (text.includes(`"${FIELDS[i]}"`)) last = i;
	// A ticket has its own short answer: the ticket first, then the money.
	if (/^\s*\{\s*"ticket"/.test(text)) return text.includes('"total"') ? 0.95 : text.includes('"merchant"') ? 0.7 : 0.3;
	return last < 0 ? 0.02 : Math.min(0.98, (last + 1) / FIELDS.length);
}

/** One pass over the scan's pieces. */
export function readScan(lines: string[]): ScanState {
	const photos: ScanPhoto[] = [];
	const log: string[] = [];
	let cur: ScanPhoto | null = null;
	let results = false;
	const byName = (name: string) => photos.find((p) => p.name === name);
	for (const raw of lines) {
		const line = String(raw ?? '');
		if (line.startsWith('@@')) {
			let ev: any;
			try {
				ev = JSON.parse(line.slice(2));
			} catch {
				continue;
			}
			const name = String(ev.name ?? '');
			if (ev.event === 'start') {
				cur = byName(name) ?? { name, stage: 'reading', text: '', bill: null, progress: 0 };
				if (!photos.includes(cur)) photos.push(cur);
				cur.stage = 'reading';
			} else if (ev.event === 'done') {
				const p: ScanPhoto | null = byName(name) ?? cur;
				if (p) {
					p.stage = ev.ok === false ? 'failed' : 'done';
					p.progress = 1;
					if (ev.error) p.error = String(ev.error);
					if (ev.merchant) p.merchant = String(ev.merchant);
					if (ev.total != null) p.total = Number(ev.total);
				}
				if (p === cur) cur = null;
			}
			continue;
		}
		if (/^--- results ---$/.test(line.trim())) {
			results = true;
			cur = null;
		}
		if (cur && !results) {
			if (/^Calling .+ \.\.\.$/.test(line.trim())) {
				cur.stage = 'model';
				log.push(line);
				continue;
			}
			if (cur.stage === 'model') {
				if (isNote(line)) {
					log.push(line.trim());
					// "asking once more": the next reply starts again.
					if (/once more|again/.test(line)) cur.text = '';
					continue;
				}
				cur.text += line;
				continue;
			}
		}
		log.push(line);
	}
	for (const p of photos) {
		if (p.text) {
			const o = parsePartialJson(p.text);
			if (o && typeof o === 'object') p.bill = billFromReply(o, 'scan:' + p.name);
			if (p.stage === 'model') p.progress = progressOf(p.text);
		}
		if (!p.bill && p.stage === 'done' && (p.merchant || p.total != null)) p.bill = billFromReply({ merchant: p.merchant, total: p.total }, 'scan:' + p.name);
	}
	const current = photos.find((p) => p.stage === 'reading' || p.stage === 'model') ?? photos[photos.length - 1] ?? null;
	return { photos, log: log.filter((l, i, a) => l.trim() || (i > 0 && a[i - 1].trim())), current };
}

/** The bill as plain text, like a printed till slip (the Raw view). */
export function billText(b: any, width = 40): string {
	if (!b) return '';
	const money = (n: number | null) => (n == null ? '' : n.toFixed(2));
	const row = (l: string, r: string) => {
		const room = Math.max(1, width - r.length - 1);
		const parts: string[] = [];
		let rest = l;
		while (rest.length > room) {
			parts.push(rest.slice(0, room));
			rest = rest.slice(room);
		}
		parts.push(rest.padEnd(room) + ' ' + r);
		return parts.join('\n');
	};
	const out: string[] = [];
	const centre = (s: string) => ' '.repeat(Math.max(0, Math.floor((width - s.length) / 2))) + s;
	if (b.merchant) out.push(centre(b.merchant));
	const meta = [b.date, b.platform, b.invoiceNo ? 'Bill ' + b.invoiceNo : ''].filter(Boolean).join(' · ');
	if (meta) out.push(centre(meta));
	out.push('-'.repeat(width));
	for (const it of b.items ?? []) {
		const q = it.qty != null && it.qty !== 1 && it.rate != null ? `  ${it.qty} x ${money(it.rate)}` : '';
		out.push(row((it.description || 'Item') + q, money(it.amount)));
	}
	const extra: [string, number | null][] = [['Subtotal', b.subtotal], ['Discount', b.discount == null ? null : -Math.abs(b.discount)], ...(b.fees ?? []).map((f: any) => [f.label || 'Charge', f.waived ? 0 : f.amount] as [string, number | null]), ['Tax', b.tax], ['Round off', b.roundOff]];
	const shown = extra.filter(([, v]) => v != null && v !== 0);
	if (shown.length) {
		out.push('-'.repeat(width));
		for (const [l, v] of shown) out.push(row(l, money(v)));
	}
	out.push('='.repeat(width));
	out.push(row('TOTAL', money(b.total)));
	if (b.paymentMethod) out.push(`Paid by ${b.paymentMethod}`);
	return out.join('\n');
}
