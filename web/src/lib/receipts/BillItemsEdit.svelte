<script lang="ts">
	// Edit the lines of a bill from the payment's edit panel: shop, date, total,
	// and each item's name, quantity and price. Same save as the receipt page.
	import { store } from '#lib/store.svelte.ts';
	import BillEditor from './BillEditor.svelte';
	import { receiptCommands, rowsFromItems, type BillRow } from './bill-lines';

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
		const before = { merchant: receipt.merchant ?? '', date: receipt.date ?? '', total: String(receipt.total ?? '') };
		const cmds = receiptCommands(receipt.id, rowsFromItems(receipt.items ?? []), rows, before, head);
		const items = rows.filter((r) => r.d.trim()).map((r, i) => ({ line: r.line ?? 1000 + i, description: r.d.trim(), qty: r.q === '' ? null : Number(r.q), amount: r.p === '' ? null : Number(r.p) }));
		await store.saveReceiptItems(receipt.id, cmds, items, { merchant: head.merchant, date: head.date, total: Number(head.total) || receipt.total });
	}
</script>

{#if open}
	<div class="items">
		<div class="head-fields">
			<label><span>Shop</span><input bind:value={head.merchant} placeholder="Shop name" /></label>
			<label><span>Date</span><input type="date" bind:value={head.date} /></label>
			<label><span>Total</span><input class="num" bind:value={head.total} inputmode="decimal" /></label>
		</div>
		<BillEditor bind:rows target={Number(head.total) || null} saveLabel="Save items" onsave={save} ondone={() => (open = false)} oncancel={() => (open = false)} />
	</div>
{:else}
	<button class="btn small" onclick={start}>Edit items, prices and quantities</button>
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
	.head-fields label {
		display: grid;
		gap: 2px;
		font-size: 12px;
		color: var(--dim-2);
	}
	.head-fields input {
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
