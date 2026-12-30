<script lang="ts">
	import { openTransaction } from '#lib/open.ts';
	// Online orders on their way: the ones that should be here by now first, with "Received it?".
	// Nothing shows while no order is on its way.
	import { store } from '#lib/store.svelte.ts';
	import { collapse } from '#lib/motion.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import DeliveryLine from '#lib/receipts/DeliveryLine.svelte';
	import type { Delivery } from '#lib/receipts/delivery.ts';

	const MOST = 3;
	let all = $state(false);
	const due = $derived(store.deliveries.filter((d) => d.state === 'waiting').sort((a, b) => Number(!!b.ask) - Number(!!a.ask) || a.dueOn.localeCompare(b.dueOn)));
	const shown = $derived(all ? due : due.slice(0, MOST));
	function open(d: Delivery) {
		if (d.billId && store.receipts.some((r: any) => r.id === d.billId)) store.openViewer(d.billId);
		else if (d.txnId) openTransaction(d.txnId);
	}
</script>

{#if due.length}
	<section class="card arriving" aria-label="Arriving" transition:collapse>
		{#if due.length > 1}<h3 class="head"><Icon name="truck" size={16} /> Arriving · {due.length}</h3>{/if}
		<ul>
			{#each shown as d (d.txnId ?? d.billId)}<li out:collapse><DeliveryLine {d} named compact={due.length > 1} onopen={() => open(d)} /></li>{/each}
		</ul>
		{#if due.length > shown.length}<button type="button" class="link" onclick={() => (all = true)}>Show {due.length - shown.length} more</button>{/if}
	</section>
{/if}

<style>
	.arriving { padding: 6px; border-radius: var(--r-xl); }
	li + li { border-top: 1px solid var(--sep); }
	ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: minmax(0, 1fr); }
	.head { display: flex; align-items: center; gap: 6px; margin: 4px 8px 2px; font-size: 13px; font-weight: 700; color: var(--pending); }
	.link { min-height: 40px; padding: 0 10px; color: var(--accent-text); font-size: 14px; font-weight: 650; }
</style>
