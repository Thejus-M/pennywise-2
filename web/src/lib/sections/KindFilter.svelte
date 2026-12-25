<script lang="ts">
	// What a payment is: petrol, a movie, a shop bill, ... as circles, each with how many the list would show.
	import { store } from '#lib/store.svelte.ts';
	import FilterTile from '#lib/ui/FilterTile.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { FILTER_KINDS, kindList, kindsOfTxn, toggleKind } from '#lib/more-filters.ts';

	const on = $derived(kindList(store.filter.kinds));
	const count = $derived.by(() => {
		const m: Record<string, number> = {};
		for (const t of store.rowsWith({ kinds: 'any' })) for (const k of kindsOfTxn(t, store.receiptsByTxn[t.id])) m[k] = (m[k] ?? 0) + 1;
		return m;
	});
	// A kind that nothing has is no choice, unless it is picked.
	const shown = $derived(FILTER_KINDS.filter((k) => count[k.id] || on.includes(k.id)));
</script>

<div class="kinds" role="group" aria-label="What it is">
	{#each shown as k (k.id)}
		<FilterTile label={k.label} count={count[k.id] ?? 0} active={on.includes(k.id)} onclick={() => store.setFilterPart('kinds', toggleKind(store.filter.kinds, k.id))}>
			{#snippet icon()}<span class="c"><Icon name={k.icon} size={22} /></span>{/snippet}
		</FilterTile>
	{:else}
		<p>No payment in this list has a photo or a kind.</p>
	{/each}
</div>

<style>
	.kinds { display: grid; grid-template-columns: repeat(auto-fill, minmax(72px, 1fr)); gap: 6px 4px; padding-top: 4px; justify-items: center; }
	.c { display: grid; place-items: center; width: 48px; height: 48px; background: var(--chip); }
	p { grid-column: 1 / -1; margin: 8px 0; color: var(--dim-2); font-size: 13px; }
</style>
