<script lang="ts">
	// The vehicle of a payment. A petrol payment with none asks once, with one tap for each vehicle; any
	// other payment shows nothing until the menu opens this (`picking`). The app never picks by itself.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import Icon from '#lib/ui/Icon.svelte';
	import { store } from '#lib/store.svelte.ts';
	import VehicleForm from './VehicleForm.svelte';
	import VehicleMark from './VehicleMark.svelte';
	import { isPetrol, lineOf } from './vehicles.ts';

	let { t, picking = $bindable(false) }: { t: any; picking?: boolean } = $props();
	const mine = $derived(store.vehicles.find((v) => v.id === t.vehicleId) ?? null);
	const petrol = $derived(isPetrol(t, store.receiptsByTxn[t.id] ?? []));
	const asks = $derived(picking || (petrol && !mine && !store.snap?.failed?.includes('vehicles')));
	let adding = $state(false);
	function pick(id: string | null) {
		picking = false;
		if (id !== (mine?.id ?? null)) void store.tagVehicle([t.id], id);
	}
</script>

{#if asks}
	<div class="ask" role="group" aria-label="Which vehicle?">
		{#if store.vehicles.length}<span class="q">Which vehicle?</span>{/if}
		{#each store.vehicles as v (v.id)}<button type="button" class="chip" aria-pressed={v.id === mine?.id} disabled={store.offline} onclick={() => pick(v.id)}><VehicleMark {v} size={26} />{v.name}</button>{/each}
		{#if mine}<button type="button" class="chip none" disabled={store.offline} onclick={() => pick(null)}>None</button>
		{:else if !store.vehicles.length}<button type="button" class="chip" disabled={store.offline} onclick={() => (adding = true)}><Icon name="plus" size={16} />Add your vehicle</button>{/if}
	</div>
{:else if mine}
	<button type="button" class="on" aria-label="Vehicle: {mine.name}. Change" disabled={store.offline} onclick={() => (picking = true)}>
		<VehicleMark v={mine} size={40} /><span><b>{mine.name}</b>{#if lineOf(mine)}<small>{lineOf(mine)}</small>{/if}</span>
	</button>
{/if}
{#if adding}<VehicleForm onclose={() => (adding = false)} onsaved={(id) => pick(id)} />{/if}

<style>
	.ask { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
	.q { font-size: 13.5px; font-weight: 600; color: var(--dim-1); }
	.chip { display: inline-flex; align-items: center; gap: 8px; min-height: 38px; padding: 0 14px 0 8px; border-radius: 999px; background: var(--chip); font-size: 14px; font-weight: 600; transition: background-color 120ms var(--ease), transform 120ms var(--ease); }
	.chip:active { transform: scale(0.97); background: var(--fill-pressed); }
	.chip[aria-pressed='true'] { background: var(--accent-container); color: var(--accent-text); }
	.none { padding-left: 14px; }
	.on { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 48px; padding: 4px; border-radius: var(--r-md); text-align: left; }
	.on span { display: grid; min-width: 0; font-size: 14.5px; overflow-wrap: anywhere; }
	.on small { color: var(--dim-2); font-size: 12.5px; }
	.on:active { background: var(--fill-pressed); }
	@media (hover: hover) { .on:hover { background: var(--fill-hover); } .chip:hover { background: var(--chip-hover); } }
	@media (pointer: coarse) { .chip { position: relative; min-height: 34px; } .chip::after { content: ''; position: absolute; inset: -5px 0; } }
	@media (prefers-reduced-motion: reduce) { .chip { transition: none; } }
</style>
