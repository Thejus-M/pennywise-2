// The widget's paper bill (Model.js billPeek / receiptExtraLines), in paise.
// A bill's figures in `details` are rupees; the total is the bill row's
// total_minor.

import type { Bill, BillItem } from '../bills.ts';

const r2 = (v: number) => Math.round(v * 100) / 100;
const toMinor = (rupees: number) => Math.round(rupees * 100);

export type PaperLine = { i: number; text: string; qty: string; amount_minor: number | null; photo: string | null; category: string | null };
export type PaperExtra = { label: string; amount_minor: number };

/** "×3" for a count other than one, "1.444 kg" for a measure, else "". */
export function qtyLabel(it: BillItem): string {
	if (it.qty == null) return '';
	const unit = it.unit ?? '';
	const count = /^(pc|pcs|nos|no)?$/i.test(unit);
	if (count) return Number(it.qty) === 1 ? '' : `×${Number(it.qty)}`;
	return `${Number(it.qty)} ${unit}`.trim();
}

function taxSum(d: NonNullable<Bill['details']>): number {
	return (d.taxes ?? []).reduce((m, t) => m + (t.cgst ?? 0) + (t.sgst ?? 0) + (t.igst ?? 0), 0);
}

/** Charges, discount, GST, round off and any gap left, so items + these = total. */
export function extraLines(b: Bill): PaperExtra[] {
	const d = b.details ?? {};
	const items = d.items ?? [];
	if (!items.length || b.total_minor == null) return [];
	const paid = b.total_minor / 100;
	const itemsSum = r2(items.reduce((s, i) => s + (i.amount ?? 0), 0));
	if (Math.abs(paid - itemsSum) < 0.005) return [];
	const out: { label: string; value: number }[] = [];
	for (const f of d.fees ?? []) if (!f.waived && f.amount) out.push({ label: f.label || 'Charges', value: r2(f.amount) });
	const disc = Math.abs(d.discount ?? 0);
	if (disc) out.push({ label: 'Discount', value: -r2(disc) });
	const roundOff = d.round_off ?? 0;
	const fees = (d.fees ?? []).reduce((m, f) => m + (f.waived ? 0 : (f.amount ?? 0)), 0);
	const base = itemsSum + fees - disc + roundOff;
	const tax = taxSum(d);
	if (tax > 0 && Math.abs(paid - (base + tax)) < Math.abs(paid - base)) out.push({ label: 'GST', value: r2(tax) });
	if (roundOff) out.push({ label: 'Round off', value: r2(roundOff) });
	const shown = out.reduce((s, x) => s + x.value, itemsSum);
	const left = r2(paid - shown);
	if (Math.abs(left) >= 0.005) {
		const label = Math.abs(left) < 1 ? 'Round off' : left > 0 ? 'Other charges' : 'Adjustment';
		const same = label === 'Round off' ? out.find((x) => x.label === 'Round off') : undefined;
		if (same) same.value = r2(same.value + left);
		else out.push({ label, value: left });
	}
	const lines = out.filter((x) => Math.abs(x.value) >= 0.005).map((x) => ({ label: x.label, amount_minor: toMinor(x.value) }));
	// GST the prices already hold is not added, but the bill still says it.
	if (tax > 0 && !lines.some((x) => x.label === 'GST')) lines.push({ label: 'incl. GST', amount_minor: toMinor(tax) });
	return lines;
}

export function paperLines(b: Bill): PaperLine[] {
	return (b.details?.items ?? []).map((it, i) => ({
		i,
		text: String(it.description ?? it.name ?? '').replace(/\s+/g, ' ').trim() || 'Item',
		qty: qtyLabel(it),
		amount_minor: it.amount == null ? null : toMinor(it.amount),
		photo: it.photo_png_b64 ? `data:image/png;base64,${it.photo_png_b64}` : null,
		category: it.category ? it.category.subcategory || it.category.category || null : null
	}));
}

/** "05 Dec 2026 · 19:42" */
export function paperSub(b: Bill): string {
	const parts: string[] = [];
	if (b.bill_on) {
		const d = new Date(`${b.bill_on}T00:00:00`);
		parts.push(d.toLocaleDateString('en-IN', { day: '2-digit', month: 'short', year: 'numeric' }));
	}
	if (b.details?.time) parts.push(b.details.time);
	return parts.join(' · ');
}
