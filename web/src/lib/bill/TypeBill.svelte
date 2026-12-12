<!-- The widget's "add a bill" by hand: item, quantity, price rows; the sum
     shows as you type. Saved as a bill on this payment (no photo). -->
<script lang="ts">
	import { untrack } from 'svelte';
	import { typeBill } from '../bills.ts';
	import { buzz } from '../haptics.ts';
	import { inr } from '../money.ts';

	let { txnId, shop = '', day, onclose }: { txnId: string; shop?: string; day: string; onclose: () => void } = $props();

	let merchant = $state(untrack(() => shop));
	let rows = $state([{ d: '', q: '', p: '' }]);
	let busy = $state(false);
	let error = $state('');

	const n = (s: string) => Number(String(s).replace(/[,₹\s]/g, ''));
	const sum = $derived(rows.reduce((t, r) => t + (Number.isFinite(n(r.p)) ? n(r.p) : 0), 0));
	const valid = $derived(rows.some((r) => r.d.trim()));

	function more(i: number, e: KeyboardEvent) {
		if (e.key === 'Enter' && i === rows.length - 1 && rows[i].d.trim()) {
			e.preventDefault();
			rows = [...rows, { d: '', q: '', p: '' }];
		}
	}
	async function save() {
		busy = true;
		error = '';
		try {
			const items = rows
				.filter((r) => r.d.trim())
				.map((r) => ({ description: r.d.trim().replace(/\s+/g, ' '), qty: n(r.q) > 0 ? n(r.q) : 1, amount: Number.isFinite(n(r.p)) ? n(r.p) : 0 }));
			await typeBill(txnId, { merchant: merchant.trim(), date: day, items });
			buzz('select');
			onclose();
		} catch (e) {
			buzz('warn');
			error = (e as Error).message;
		} finally {
			busy = false;
		}
	}
</script>

<div class="tb">
	<input class="shop" bind:value={merchant} placeholder="Shop" maxlength="120" aria-label="Shop" />
	<div class="hdr" aria-hidden="true"><span>Item</span><span>Qty</span><span>Price</span><span></span></div>
	{#each rows as r, i (i)}
		<div class="r">
			<input bind:value={r.d} placeholder="Item" aria-label="Item {i + 1}" onkeydown={(e) => more(i, e)} />
			<input bind:value={r.q} placeholder="1" inputmode="decimal" aria-label="Quantity {i + 1}" onkeydown={(e) => more(i, e)} />
			<input bind:value={r.p} placeholder="₹" inputmode="decimal" aria-label="Price {i + 1}" onkeydown={(e) => more(i, e)} />
			<button class="x" aria-label="Remove row {i + 1}" disabled={rows.length === 1} onclick={() => (rows = rows.filter((_, j) => j !== i))}>×</button>
		</div>
	{/each}
	<div class="foot">
		<button class="q" onclick={() => ((rows = [...rows, { d: '', q: '', p: '' }]), buzz('tap'))}>+ Item</button>
		<span class="sum">Sum <b>{inr(Math.round(sum * 100))}</b></span>
	</div>
	{#if error}<p class="err" role="alert">{error}</p>{/if}
	<div class="acts">
		<button class="primary" disabled={!valid || busy} onclick={save}>{busy ? 'Saving…' : 'Save bill'}</button>
		<button onclick={onclose}>Cancel</button>
	</div>
</div>

<style>
	.tb {
		display: grid;
		gap: 6px;
		padding: 12px;
		border-radius: 8px;
		border: 1px solid rgb(var(--fg-rgb) / 0.1);
		background: rgb(var(--fg-rgb) / 0.04);
	}
	.hdr,
	.r {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 56px 88px 32px;
		gap: 6px;
		align-items: center;
	}
	.hdr {
		font-size: var(--t-xs);
		color: var(--muted);
		letter-spacing: 0.06em;
		text-transform: uppercase;
	}
	.r input {
		min-width: 0;
		min-height: 38px;
	}
	.r input:nth-child(n + 2) {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.x {
		all: unset;
		text-align: center;
		cursor: pointer;
		color: var(--muted);
		font-size: 18px;
	}
	.x:disabled {
		opacity: 0.3;
	}
	.foot {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}
	.q {
		all: unset;
		cursor: pointer;
		color: var(--accent-ink);
		font-size: var(--t-sm);
		min-height: 32px;
	}
	.sum {
		font-variant-numeric: tabular-nums;
	}
	.acts {
		display: flex;
		gap: var(--s-2);
	}
	.err {
		color: var(--danger);
		margin: 0;
	}
</style>
