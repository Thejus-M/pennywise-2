<script lang="ts">
	// One petrol payment in one card: the vehicle, the pump, what it cost in the end, the litres, and what the
	// dashboard said. Its photos open from here. What is not known has no place in it.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { rupees as rs, grouped } from '#lib/format.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
	import { km } from '#lib/receipts/kinds.ts';
	import { store, M } from '#lib/store.svelte.ts';
	import VehicleMark from './VehicleMark.svelte';
	import VehicleTag from './VehicleTag.svelte';
	import { fillsOf, type FuelPhotos } from './vehicles.ts';

	let { t, photos, picking = $bindable(false) }: { t: any; photos: FuelPhotos; picking?: boolean } = $props();
	const { slip, dash } = $derived(photos);
	const mine = $derived(store.vehicles.find((v) => v.id === t.vehicleId) ?? null);
	const fill = $derived(fillsOf([t], () => [slip, dash].filter(Boolean), store.today)[0]);
	const back = $derived<any[]>(t.fuelBack ? store.transactions.filter((x: any) => x.fuelReturn && x.refundOf === t.id) : []);
	const cost = $derived(-t.amount - (t.fuelBack ?? 0));
	const due = $derived(fill?.due ?? null);
	const pump = $derived([slip?.merchant, (slip?.time || dash?.trip?.time) && M.formatClock(slip?.time || dash.trip.time)].filter(Boolean).join(' · '));
	const rate = $derived(slip?.facts?.rate ?? slip?.items?.[0]?.rate ?? dash?.facts?.rate ?? null);
	const trip = $derived(dash?.trip?.trip_tenths ?? null);
	const bars = $derived(dash?.trip?.fuel_bars ?? null);
	const most = $derived(dash?.trip?.fuel_max ?? 0);
	const barText = $derived(bars === null ? '' : most ? `${bars} of ${most} fuel bars` : `${bars} fuel ${bars === 1 ? 'bar' : 'bars'}`);
	const menu = $derived<MenuItem[]>(back.length ? [{ icon: 'unlink', label: 'The return is not for this payment', disabled: store.offline, run: () => void store.unlinkRefund(back[0].id) }] : []);
	const shots = $derived([slip && { r: slip, label: 'Open the bill' }, dash && { r: dash, label: 'Open the dashboard' }].filter(Boolean) as { r: any; label: string }[]);
</script>

<section class="fuel" aria-label="Petrol">
	{#if !mine || picking}<VehicleTag {t} bind:picking />{/if}
	<div class="top">
		{#if mine}
			<button type="button" class="who" aria-label="Vehicle: {mine.name}. Change" disabled={store.offline} onclick={() => (picking = !picking)}>
				<VehicleMark v={mine} size={40} /><span><b>{mine.name}</b>{#if pump}<small>{pump}</small>{/if}</span>
			</button>
		{:else if pump}<span class="who"><Icon name="fuel" size={20} /><span><b>{pump}</b></span></span>{/if}
		{#each shots as s (s.r.id)}
			<button type="button" class="shot" aria-label={s.label} title={s.label} onclick={() => store.openViewer(s.r.id)}>
				{#if s.r.thumbPath || s.r.storedPath}<img src={store.smallPhotoUrl(s.r.id)} alt="" loading="lazy" />{:else}<Icon name={s.r === dash ? 'fuel' : 'receipt'} size={18} />{/if}
			</button>
		{/each}
		{#if menu.length}<Menu items={menu} label="More about the petrol" />{/if}
	</div>
	<dl>
		<div><dt>Petrol cost</dt><dd class="num">{rs(cost)}</dd>
			{#if back.length}<small>{rs(t.fuelBack)} back on {M.formatDate(back[0].date)}</small>
			{:else if due}<small class:late={due.late}>{rs(due.amount)} {due.late ? 'did not come back' : 'should come back'}</small>{/if}</div>
		{#if fill?.litres}<div><dt>Litres</dt><dd class="num">{grouped(fill.litres, 2)} L</dd>{#if rate}<small>{rs(rate)} a litre</small>{/if}</div>{/if}
		{#if trip !== null || bars !== null}<div><dt>{trip !== null ? 'Trip meter' : 'Fuel left'}</dt>
			{#if trip !== null}<dd class="num">{km(trip)} km</dd>{/if}
			{#if bars !== null}<small class="gauge" role="img" aria-label={barText}>{#if most}<span class="bars">{#each { length: most } as _, i (i)}<i class:on={i < bars}></i>{/each}</span>{:else}{barText}{/if}</small>
			{:else if trip !== null && !dash.trip.trip_sure}<small class="late">Decimal point not clear</small>{/if}</div>{/if}
		{#if fill?.perKm}<div><dt>Each km</dt><dd class="num">{rs(fill.perKm)}</dd>{#if fill.kmPerLitre}<small>{grouped(fill.kmPerLitre, 1)} km a litre</small>{/if}</div>{/if}
	</dl>
</section>

<style>
	.fuel { display: grid; gap: 10px; min-width: 0; padding: 10px 12px 12px; border-radius: var(--r-lg); background: var(--surface); container-type: inline-size; }
	.top { display: flex; align-items: center; gap: 8px; }
	.who { flex: 1; min-width: 0; display: flex; align-items: center; gap: 10px; min-height: 44px; border-radius: var(--r-md); text-align: left; }
	.who > span { min-width: 0; display: grid; }
	.who b, .who small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.who b { font-size: 15px; }
	small { color: var(--dim-2); font-size: 12.5px; line-height: 1.35; }
	.late { color: var(--pending); }
	.shot { flex: none; display: grid; place-items: center; width: 44px; height: 44px; overflow: hidden; border-radius: var(--r-md); background: var(--chip); color: var(--dim-1); }
	.shot img { width: 100%; height: 100%; object-fit: cover; }
	.who:active, .shot:active { opacity: .7; }
	dl { margin: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 8px 14px; }
	@container (min-width: 480px) { dl { grid-template-columns: repeat(4, auto); } }
	dl > div { min-width: 0; display: grid; align-content: start; }
	dt { color: var(--dim-2); font-size: 12px; }
	dd { margin: 0; font-size: 15.5px; font-weight: 700; }
	.gauge { display: flex; align-items: center; min-height: 17px; }
	.bars { display: flex; gap: 3px; }
	.bars i { width: 12px; height: 9px; border-radius: 2px; background: var(--track); }
	.bars i.on { background: var(--credit); }
	@media (hover: hover) { button.who:hover { background: var(--fill-hover); } }
</style>
