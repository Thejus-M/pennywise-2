<script lang="ts">
	// The user's vehicles: a picture, the basic facts, and what each one costs. Petrol with no vehicle yet is
	// asked for here too, a few at a time.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Cluster from '#lib/vehicles/Cluster.svelte';
	import VehicleForm from '#lib/vehicles/VehicleForm.svelte';
	import VehicleTag from '#lib/vehicles/VehicleTag.svelte';
	import { costsOf, isPetrol, type Vehicle } from '#lib/vehicles/vehicles.ts';
	import { costOf, refundedMap } from '#lib/insights.ts';
	import { openTransaction } from '#lib/open.ts';
	import { store, M } from '#lib/store.svelte.ts';

	let adding = $state(false);
	let edit = $state<Vehicle | null>(null);
	let all = $state(false);
	const byId = $derived(new Map<string, any>(store.transactions.map((t: any) => [t.id, t])));
	const refunded = $derived(refundedMap(store.transactions));
	const bills = (id: string): any[] => store.receiptsByTxn[id] ?? [];
	const cards = $derived(store.vehicles.map((v) => {
		const rows = v.txns.map((id) => byId.get(id)).filter(Boolean);
		return { v, rows, c: costsOf(rows, bills, (t) => costOf(t, refunded)) };
	}));
	const open = $derived(store.transactions.filter((t: any) => !t.vehicleId && isPetrol(t, bills(t.id))));
	const rs = (n: number) => '₹' + M.formatGrouped(n);
</script>

<main class="pw-page page" class:wide={store.wide}>
	<PageHeader title="Vehicles">
		{#snippet actions()}{#if store.vehicles.length}<Button icon="plus" onclick={() => (adding = true)}>Add</Button>{/if}{/snippet}
	</PageHeader>

	{#if !store.vehicles.length && store.failed.includes('vehicles')}
		<EmptyState error title="Your vehicles did not load" text="They are safe on the server."><Button onclick={() => store.refresh()}>Try again</Button></EmptyState>
	{:else if store.snap && !store.vehicles.length}
		<EmptyState title="Car or bike?" text="Add your vehicles. Then each petrol payment can say which one it was for."><Button kind="main" onclick={() => (adding = true)}>Add a vehicle</Button></EmptyState>
	{/if}

	{#if store.vehicles.length && open.length}
		<section class="card" aria-label="Petrol with no vehicle">
			<h2>Which vehicle?</h2>
			<ul class="open">{#each open.slice(0, all ? 50 : 3) as t (t.id)}<li>
				<button type="button" class="pay" onclick={() => openTransaction(t.id)}><span>{M.transactionDisplayName(t, store.merchantNames)}<small>{M.formatFullDate(t.date)}</small></span><b class="num">{rs(Math.abs(t.amount))}</b></button>
				<VehicleTag {t} />
			</li>{/each}</ul>
			{#if open.length > 3 && !all}<Button small kind="quiet" onclick={() => (all = true)}>Show {open.length - 3} more</Button>{/if}
		</section>
	{/if}

	{#if store.snap?.fuelReturns}
		<section class="card back">
			<div><h2>{store.snap.fuelReturns} petrol {store.snap.fuelReturns === 1 ? 'return' : 'returns'} came back</h2><p>The card took 1% more at the pump and gave it back later. Put each one in its petrol payment?</p></div>
			<Button kind="tonal" disabled={store.offline} onclick={() => void store.matchFuelReturns()}>Yes, put them in</Button>
		</section>
	{/if}

	<div class="grid" class:one={store.vehicles.length === 1}>
		{#each cards as { v, rows, c } (v.id)}<Cluster {v} {rows} {c} {bills} onedit={() => (edit = v)} />{/each}
	</div>
</main>
{#if adding}<VehicleForm onclose={() => (adding = false)} />{/if}
{#if edit}<VehicleForm vehicle={edit} onclose={() => (edit = null)} />{/if}

<style>
	.page { display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; align-content: start; }
	h2 { margin: 0; font-size: 17px; font-weight: 700; overflow-wrap: anywhere; }
	section.card { padding: 14px 16px; display: grid; gap: 8px; }
	section h2 { font-size: 15px; }
	ul { list-style: none; margin: 0; padding: 0; }
	.open { display: grid; gap: 12px; }
	.open li { display: grid; gap: 4px; }
	.open :global(.q) { display: none; }
	.pay { display: flex; justify-content: space-between; align-items: center; gap: 12px; width: 100%; min-height: 48px; padding: 4px; border-radius: var(--r-md); text-align: left; font-size: 14.5px; }
	.pay span { min-width: 0; display: grid; overflow-wrap: anywhere; }
	.pay small { color: var(--dim-2); font-size: 12.5px; }
	.pay:active { background: var(--fill-pressed); }
	.grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 420px), 1fr)); gap: 14px; align-items: start; }
	.grid.one { max-width: 760px; }
	.back { grid-template-columns: minmax(0, 1fr); }
	.back p { margin: 2px 0 0; color: var(--dim-2); font-size: 13.5px; line-height: 1.4; }
	.back :global(button) { justify-self: start; }
	@media (hover: hover) { .pay:hover { background: var(--fill-hover); } }
</style>
