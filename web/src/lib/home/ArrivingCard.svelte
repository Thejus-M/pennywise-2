<script lang="ts">
	// Online orders that should be here by now: "Received it?" for each. Nothing
	// shows while no order is due.
	import { store } from '#lib/store.svelte.ts';
	import { goto } from '$app/navigation';
	import { collapse } from '#lib/motion.ts';
	import DeliveryLine from '#lib/receipts/DeliveryLine.svelte';
	import type { Delivery } from '#lib/receipts/delivery.ts';

	const MOST = 3;
	let all = $state(false);
	const due = $derived(store.deliveries.filter((d) => d.ask));
	const shown = $derived(all ? due : due.slice(0, MOST));
	function open(d: Delivery) {
		if (d.billId && store.receipts.some((r: any) => r.id === d.billId)) store.openViewer(d.billId);
		else if (d.txnId) {
			store.clearFilters();
			store.openId = d.txnId;
			void goto('/transactions');
		}
	}
</script>

{#if due.length}
	<section class="card arriving" aria-label="Received it?" transition:collapse>
		<h2>Received it?</h2>
		<ul>
			{#each shown as d (d.txnId ?? d.billId)}<li out:collapse><DeliveryLine {d} named onopen={() => open(d)} /></li>{/each}
		</ul>
		{#if due.length > shown.length}<button type="button" class="link" onclick={() => (all = true)}>Show {due.length - shown.length} more</button>{/if}
	</section>
{/if}

<style>
	.arriving { padding: 12px 12px 8px; }
	h2 { margin: 0 4px 2px; font-size: 15px; font-weight: 700; }
	ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: minmax(0, 1fr); }
	.link { min-height: 40px; padding: 0 4px; color: var(--accent-text); font-size: 13.5px; font-weight: 650; }
</style>
