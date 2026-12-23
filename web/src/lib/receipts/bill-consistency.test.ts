// Guards the bill table's consistency: a bill with items always shows the same table (header,
// Qty/Price/Amount columns, category badges, split bars), whether or not its payment is loaded.
import { describe, expect, it } from 'vitest';

const files = import.meta.glob('./*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
const src = (f: string) => files[f] ?? '';

describe('bill table consistency', () => {
	it('the bill window draws every bill with the one text bill, whatever its state', () => {
		const v = src('./BillViewer.svelte');
		expect(v.match(/<KindBody /g)?.length).toBe(1);
		expect(v).not.toMatch(/\{#if txn\}\s*<KindBody/);
		expect(src('./ReceiptPeek.svelte')).toContain('<KindBody {receipt} {txn} compact />');
		expect(src('./KindBody.svelte').match(/<BillPaper /g)?.length).toBe(1);
	});
	it('the text bill takes its sums from slipLines, never its own', () => {
		const p = src('./BillPaper.svelte');
		expect(p).toContain('slipLines(receipt)');
		expect(p).not.toMatch(/items\.reduce/);
	});
	it('the Item/Qty/Price/Amount grid is defined in one place', () => {
		const b = src('./BillBoard.svelte');
		expect(b).toContain('--cols: minmax(0, 1fr) 3.2em 5.6em 5.6em');
		expect(b.match(/grid-template-columns: var\(--cols\)/g)?.length).toBe(2);
		for (const f of ['./BillSlip.svelte', './BillPaper.svelte', './BillEditor.svelte']) expect(src(f)).not.toMatch(/\.row5\s*\{/);
	});
});
