<script lang="ts">
	import DayInput from '#lib/ui/DayInput.svelte';
	import Button from '#lib/ui/Button.svelte';
	// Edit the lines of a bill from the payment's edit panel: shop, date, total,
	// and each item's name, quantity and price. Same save as the receipt page.
	import { store } from '#lib/store.svelte.ts';
	import BillEditor from './BillEditor.svelte';
	import { receiptCommands, rowsFromItems, itemsFromRows, namedRows, parseAmount, type BillRow } from './bill-lines';

	let { receipt }: { receipt: any } = $props();
	let open = $state(false);
	let rows = $state<BillRow[]>([]);
	let head = $state({ merchant: '', date: '', total: '' });

	function start() {
		rows = rowsFromItems(receipt.items ?? []);
		if (rows.length === 0) rows = [{ d: '', q: '', p: '' }];
		head = { merchant: receipt.merchant ?? '', date: receipt.date ?? '', total: String(receipt.total ?? '') };
		open = true;
	}
	async function save() {
		const total = parseAmount(head.total);
		if (total == null || total <= 0) throw new Error('The total must be a number above 0.');
		for (const r of rows) {
			if (r.q.trim() && parseAmount(r.q) == null) throw new Error(`Quantity "${r.q}" is not a number.`);
			if (r.p.trim() && parseAmount(r.p) == null) throw new Error(`Price "${r.p}" is not a number.`);
		}
		const before = { merchant: receipt.merchant ?? '', date: receipt.date ?? '', total: String(receipt.total ?? '') };
		const cmds = receiptCommands(receipt.id, rowsFromItems(receipt.items ?? []), namedRows(rows), before, head);
		await store.saveReceiptItems(receipt.id, cmds, itemsFromRows(rows), { merchant: head.merchant, date: head.date, total });
	}
</script>

{#if open}
	<div class="items">
		<div class="head-fields">
			<label><span>Shop</span><input bind:value={head.merchant} placeholder="Shop name" /></label>
			<div class="f"><span>Date</span><DayInput label="Date" bind:value={head.date} /></div>
			<label><span>Total</span><input class="num" bind:value={head.total} inputmode="decimal" /></label>
		</div>
		<BillEditor bind:rows target={parseAmount(head.total)} saveLabel="Save items" onsave={save} ondone={() => (open = false)} oncancel={() => (open = false)} />
	</div>
{:else}
	<Button small onclick={start}>Edit items, prices and quantities</Button>
{/if}

<style>
	.items {
		display: grid;
		gap: 10px;
	}
	.head-fields {
		display: grid;
		grid-template-columns: 1fr 1fr 96px;
		gap: 8px;
	}
	.head-fields label, .f {
		display: grid;
		gap: 2px;
		font-size: 12px;
		color: var(--dim-2);
	}
	.head-fields input, .f :global(.day > input) {
		height: 40px;
		padding: 0 10px;
		border-radius: var(--r-md);
		background: var(--surface);
		font-size: 16px;
		color: var(--fg);
		min-width: 0;
	}
	@media (max-width: 520px) {
		.head-fields {
			grid-template-columns: 1fr 1fr;
		}
		.head-fields label:first-child {
			grid-column: 1 / -1;
		}
	}
</style>
