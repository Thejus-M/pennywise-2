// Guards the bill table's consistency: a bill with items always shows the same table (header,
// Qty/Price/Amount columns, category badges, split bars), whether or not its payment is loaded.
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const src = (f: string) => readFileSync(new URL(f, import.meta.url), 'utf8');

describe('bill table consistency', () => {
	it('ReceiptView picks the table by items, never by the payment being loaded', () => {
		const v = src('./ReceiptView.svelte');
		const table = v.indexOf('{:else if slip && (txn || hasItems)}');
		const slip = v.indexOf('<BillSlip {receipt} />');
		expect(table).toBeGreaterThan(0);
		expect(slip).toBeGreaterThan(table);
		expect(v).toContain('<BillBoard {receipt} txn={txn ?? null} />');
	});
	it('the Item/Qty/Price/Amount grid is defined in one place', () => {
		const b = src('./BillBoard.svelte');
		expect(b).toContain('--cols: minmax(0, 1fr) 3.2em 5.6em 5.6em');
		expect(b.match(/grid-template-columns: var\(--cols\)/g)?.length).toBe(2);
		for (const f of ['./BillSlip.svelte', './ReceiptView.svelte', './BillEditor.svelte']) expect(src(f)).not.toMatch(/\.row5\s*\{/);
	});
});
