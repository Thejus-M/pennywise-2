// Bills (build step 15): photos of shop bills, read on the server by the
// local reader and linked to the payment that paid for them.

import { upload } from './api.ts';

export type BillItem = { description?: string; name?: string; amount?: number; qty?: number; unit?: string; rate?: number; original?: number; photo_png_b64?: string; category?: { category: string; subcategory: string; from?: 'item' | 'bill' } };
export type BillTxn = { id: string; booked_on: string; amount_minor: number; text: string; payee: string | null };
export type Bill = {
	id: string;
	state: 'reading' | 'read' | 'failed';
	error: string | null;
	merchant: string | null;
	bill_on: string | null;
	total_minor: number | null;
	tax_minor: number | null;
	details: {
		items?: BillItem[];
		taxes?: { rate?: number; taxable?: number; cgst?: number; sgst?: number; igst?: number }[];
		fees?: { label?: string; amount?: number; waived?: boolean }[];
		time?: string;
		discount?: number;
		round_off?: number;
		manual?: boolean;
		payment_method?: string;
		category?: { category: string; subcategory?: string } | null;
		warnings?: string[];
		saved?: number;
		subtotal?: number;
	} | null;
	link_state: 'none' | 'suggested' | 'linked' | 'rejected';
	certainty: number | null;
	source: 'auto' | 'user' | null;
	txn: BillTxn | null;
	created_at: string;
};

export function photoUrl(id: string): string {
	return `/api/v1/bills/${encodeURIComponent(id)}/photo`;
}

const MAX_SIDE = 2400;

/** A phone photo as a JPEG of at most 2400 px a side (smaller to send; HEIC
 *  and other kinds the server does not take become JPEG). */
async function prepare(file: File): Promise<Blob> {
	const ok = ['image/jpeg', 'image/png', 'image/webp'].includes(file.type);
	if (ok && file.size <= 3 * 1024 * 1024) return file;
	try {
		const bmp = await createImageBitmap(file);
		const scale = Math.min(1, MAX_SIDE / Math.max(bmp.width, bmp.height));
		const c = document.createElement('canvas');
		c.width = Math.round(bmp.width * scale);
		c.height = Math.round(bmp.height * scale);
		c.getContext('2d')!.drawImage(bmp, 0, 0, c.width, c.height);
		bmp.close();
		const blob = await new Promise<Blob | null>((r) => c.toBlob(r, 'image/jpeg', 0.9));
		return blob ?? file;
	} catch {
		return file;
	}
}

/** Upload one bill photo; with `txnId` it belongs to that payment. */
export async function addBill(file: File, txnId?: string): Promise<string> {
	const body = await prepare(file);
	const q = txnId ? `?txn=${encodeURIComponent(txnId)}` : '';
	const r = await upload<{ id: string }>(`/bills${q}`, body);
	return r.id;
}

/** Rupees from the reader (a float) as paise. */
export function paise(rupees: number | undefined | null): number | null {
	return typeof rupees === 'number' && isFinite(rupees) ? Math.round(rupees * 100) : null;
}

/** A bill typed by hand (the widget's "add a bill"): a blank photo stands in,
 *  the items are saved as read. Returns the bill id. */
export async function typeBill(
	txnId: string,
	f: { merchant?: string; date?: string; items: { description: string; qty: number; amount: number }[] }
): Promise<string> {
	const c = document.createElement('canvas');
	c.width = c.height = 8;
	const ctx = c.getContext('2d')!;
	ctx.fillStyle = '#fff';
	ctx.fillRect(0, 0, 8, 8);
	const blank = await new Promise<Blob>((r) => c.toBlob((b) => r(b!), 'image/png'));
	const { id } = await upload<{ id: string }>(`/bills?txn=${encodeURIComponent(txnId)}&read=0`, blank);
	const total = Math.round(f.items.reduce((s, i) => s + i.amount, 0) * 100) / 100;
	const { run } = await import('./ledger.svelte.ts');
	await run('bill.edit', { id, merchant: f.merchant || undefined, date: f.date, total, details: { manual: true, items: f.items } }, 'Bill saved');
	return id;
}
