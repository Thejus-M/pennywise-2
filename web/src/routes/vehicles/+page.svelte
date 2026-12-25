<script lang="ts">
	// The user's vehicles: a picture, the basic facts, and what each one costs. Petrol with no vehicle yet is
	// asked for here too, a few at a time.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { grouped } from '#lib/format.ts';
	import { slide } from 'svelte/transition';
	import { quintOut, reduced } from '#lib/motion.ts';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import VehicleForm from '#lib/vehicles/VehicleForm.svelte';
	import VehicleTag from '#lib/vehicles/VehicleTag.svelte';
	import { costsOf, factsOf, iconOf, isPetrol, lineOf, photoOf, type Vehicle } from '#lib/vehicles/vehicles.ts';
	import { costOf, refundedMap } from '#lib/insights.ts';
	import { openTransaction } from '#lib/open.ts';
	import { store, M } from '#lib/store.svelte.ts';

	let adding = $state(false);
	let edit = $state<Vehicle | null>(null);
	let openId = $state('');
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
	const one = (n: number) => String(Math.round(n * 10) / 10);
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

	<div class="grid">
		{#each cards as { v, rows, c } (v.id)}
			<article class="card veh" aria-label={v.name}>
				{#if photoOf(v)}<img class="pic" src={photoOf(v)} alt={v.model || v.name} loading="lazy" />{/if}
				<div class="top">
					{#if !photoOf(v)}<span class="ic"><Icon name={iconOf(v.kind)} size={24} /></span>{/if}
					<div class="nm"><h2>{v.name}</h2>{#if lineOf(v)}<p>{lineOf(v)}</p>{/if}{#if factsOf(v)}<p>{factsOf(v)}</p>{/if}</div>
					<Button small kind="quiet" icon="pencil" label="Change {v.name}" disabled={store.offline} onclick={() => (edit = v)}>Change</Button>
				</div>
				{#if rows.length}
					<dl>
						{#if c.fills}<div><dt>Petrol</dt><dd class="num">{rs(c.petrol)}</dd><small>{c.fills} {c.fills === 1 ? 'fill' : 'fills'}{c.litres ? ` · ${one(c.litres)} L` : ''}</small></div>{/if}
						{#if c.perKm !== null}<div><dt>For each km</dt><dd class="num">₹{c.perKm.toFixed(2)}</dd></div>{/if}
						{#if c.kmPerLitre !== null}<div><dt>With a litre</dt><dd class="num">{one(c.kmPerLitre)} km</dd></div>{/if}
						{#if c.odometer !== null}<div><dt>Driven in all</dt><dd class="num">{grouped(c.odometer, 0)} km</dd></div>{/if}
						{#if c.other}<div><dt>Other costs</dt><dd class="num">{rs(c.other)}</dd></div>{/if}
					</dl>
					<button type="button" class="more" aria-expanded={openId === v.id} onclick={() => (openId = openId === v.id ? '' : v.id)}>{rows.length} {rows.length === 1 ? 'payment' : 'payments'}<Icon name={openId === v.id ? 'up' : 'down'} size={14} /></button>
					{#if openId === v.id}
						<div transition:slide={{ duration: reduced() ? 0 : 220, easing: quintOut }}>
							<ul class="rows">{#each rows.slice(0, 30) as t (t.id)}<li><button type="button" class="pay" onclick={() => openTransaction(t.id)}><span>{M.transactionDisplayName(t, store.merchantNames)}<small>{M.formatFullDate(t.date)}</small></span><b class="num">{rs(Math.abs(t.amount))}</b></button></li>{/each}</ul>
							{#if v.about}<p class="about">{v.about}{#if v.source_url}{' '}<a href={v.source_url} target="_blank" rel="noreferrer noopener">From Wikipedia</a>{/if}</p>{/if}
						</div>
					{/if}
				{/if}
			</article>
		{/each}
	</div>
</main>
{#if adding}<VehicleForm onclose={() => (adding = false)} />{/if}
{#if edit}<VehicleForm vehicle={edit} onclose={() => (edit = null)} />{/if}

<style>
	.page { display: grid; gap: 14px; align-content: start; }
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
	.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(min(100%, 340px), 1fr)); gap: 14px; align-items: start; }
	.veh { padding: 0 16px 14px; overflow: hidden; display: grid; grid-template-columns: minmax(0, 1fr); gap: 12px; justify-items: start; }
	.veh > * { width: 100%; }
	.pic { width: calc(100% + 32px); max-width: none; margin: 0 -16px; aspect-ratio: 16 / 9; object-fit: cover; background: var(--chip); }
	.top { display: flex; align-items: flex-start; gap: 12px; }
	.top:first-child { padding-top: 14px; }
	.ic { flex: none; display: grid; place-items: center; width: 44px; height: 44px; border-radius: var(--r-md); background: var(--chip); color: var(--dim-1); }
	.nm { flex: 1; min-width: 0; }
	.nm p { margin: 2px 0 0; color: var(--dim-2); font-size: 13px; overflow-wrap: anywhere; }
	dl { margin: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 12px; }
	dt, dl small { color: var(--dim-2); font-size: 12.5px; }
	dd { margin: 1px 0 0; font-size: 18px; font-weight: 700; }
	.more { display: inline-flex; align-items: center; gap: 6px; min-height: 44px; color: var(--dim-1); font-size: 13.5px; font-weight: 600; }
	.about { color: var(--dim-2); font-size: 13px; line-height: 1.45; }
	.about a { color: var(--accent-text); font-weight: 600; }
	@media (hover: hover) { .pay:hover { background: var(--fill-hover); } }
</style>
