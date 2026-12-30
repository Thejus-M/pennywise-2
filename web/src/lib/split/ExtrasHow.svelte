<script lang="ts">
	// Tax and charges on top of the items: each person pays the same part, or a part like their items.
	// A tax that the prices have in them already is only shown: it is added to nobody.
	import Segment from '#lib/ui/Segment.svelte';
	import { money as r } from '#lib/format.ts';

	let { extras, tax = 0, mode, people, onpick }: { /** What the total has beyond the items. */ extras: number; /** The tax that the bill prints. */ tax?: number; mode: 'equal' | 'percent'; /** How many share it. */ people: number; onpick: (m: 'equal' | 'percent') => void } = $props();
	const on = $derived(Math.abs(extras) >= 0.01);
	const inside = $derived(tax > 0 && Math.abs(extras) < tax / 2);
</script>

{#if on}
	<div class="x"><span>{extras > 0 ? 'Tax and charges' : 'Discount'}</span><b class="num">{r(extras)}</b></div>
	{#if people > 1}<Segment full label="How to split it" value={mode} {onpick} options={[{ id: 'equal', label: 'Equally' }, { id: 'percent', label: 'By percentage', title: 'Each person pays the same percentage of it as of the items' }]} />{/if}
{/if}
{#if inside}<div class="x in"><span>Tax <small>in the prices already</small></span><span class="num">{r(tax)}</span></div>{/if}

<style>
	.x { display: flex; justify-content: space-between; gap: 12px; min-height: 32px; align-items: center; font-size: 14px; color: var(--dim-1); }
	.in { color: var(--dim-2); }
	small { font-size: 12px; }
</style>
