<script lang="ts">
	import { rupees as rs, grouped } from '#lib/format.ts';
	// The scooter's dashboard at a fill, drawn as the instrument it is: the trip
	// meter in large digits, the fuel blocks and the clock. Beside it, what was
	// paid and what each km cost since the fill before (worked out by the server).
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import InlineEdit from '#lib/ui/InlineEdit.svelte';
	import { empties } from '#lib/receipts/empties.ts';
	import { km, litres, noDashboard } from '../kinds.ts';
	import Button from '#lib/ui/Button.svelte';

	let { receipt, txn = null, editable = false }: { receipt: any; txn?: any; editable?: boolean } = $props();
	const blank = empties();
	/** Has this value, or it can be added now. */
	const show = (v: unknown) => (v !== null && v !== undefined && v !== '') || (editable && blank());
	const p = $derived(receipt.trip ?? {});
	const save = (set: Record<string, unknown>, what: string) => store.editBill(receipt.id, [{ op: 'block', block: 'trip', set }], `${what} saved.`);
	/** Paid, less the card's 1% that came back. */
	const net = $derived(txn ? Math.abs(txn.amount) - (txn.fuelBack ?? 0) : 0);
	/** Nothing of a dashboard was read: a pump's bill, or a photo that is not clear. */
	const none = $derived(noDashboard(receipt));
	const has = $derived(p.trip_tenths != null);
	const since = $derived(receipt.facts?.since ?? null);
	const most = $derived(p.fuel_max ?? 0);
	const setKm = (v: string | number | null) => save({ trip_tenths: v == null ? null : Math.round(Number(v) * 10), trip_sure: v != null }, 'Trip');
</script>

<article class="dash" aria-label="Petrol dashboard">
	{#if none}
		<div class="none">
			<p><b>No dashboard was found in this photo.</b><br />Is it the bill of the petrol pump?</p>
			{#if receipt.storedPath && !store.offline}<Button small kind="tonal" onclick={() => store.setBillKind(receipt.id, 'bill')}>Read it as a bill</Button>{/if}
		</div>
	{/if}
	{#if !none || p.time || (editable && blank())}<div class="panel">
		{#if show(p.time)}<div class="clock num"><InlineEdit value={p.time} text={p.time ? M.formatClock(p.time) : ''} kind="time" label="Time on the dashboard" {editable} empty="Add the time" allowEmpty onsave={(v) => save({ time: v }, 'Time')} /></div>{/if}
		{#if show(p.trip_tenths)}<p class="trip">
			<small>Trip</small>
			<b class="num"><InlineEdit value={has ? p.trip_tenths / 10 : null} text={has ? km(p.trip_tenths) : ''} kind="number" label="Trip in km" {editable} empty="– – –" allowEmpty align="right" onsave={setKm} /></b>
			<span>km</span>
		</p>{/if}
		{#if most > 0}
			<div class="fuel" role="img" aria-label="{p.fuel_bars} of {most} fuel blocks">
				<Icon name="fuel" size={18} />
				<span class="bars">{#each { length: most } as _, i (i)}<i class:on={i < p.fuel_bars}></i>{/each}</span>
			</div>
		{:else if show(p.fuel_bars)}
			<div class="fuel"><Icon name="fuel" size={18} /><InlineEdit value={p.fuel_bars} text={p.fuel_bars != null ? `${p.fuel_bars} ${p.fuel_bars === 1 ? 'block' : 'blocks'} left` : ''} kind="number" label="Fuel blocks left" {editable} empty="Add fuel blocks" allowEmpty onsave={(v) => save({ fuel_bars: v == null ? null : Math.max(0, Math.min(20, Math.round(Number(v)))) }, 'Fuel')} /></div>
		{/if}
		{#if p.odometer_km != null}<p class="odo num">{grouped(p.odometer_km, 0)} km in all</p>{/if}
	</div>{/if}

	{#if has && !p.trip_sure && !receipt.scanning}
		<div class="check">
			<p><Icon name="question" size={16} /><span>The decimal point is not clear in the photo. Which one is right?</span></p>
			{#if editable}
				<div class="pick">
					<button type="button" class="num" onclick={() => save({ trip_sure: true }, 'Trip')}>{km(p.trip_tenths)} km</button>
					<button type="button" class="num" onclick={() => save({ trip_tenths: p.trip_tenths * 10, trip_sure: true }, 'Trip')}>{km(p.trip_tenths * 10)} km</button>
				</div>
			{/if}
		</div>
	{/if}

	<dl>
		{#if txn}<div><dt>Petrol cost</dt><dd>{rs(net)}</dd></div>{/if}
		{#if show(receipt.date)}<div><dt>Date</dt><dd><InlineEdit value={receipt.date} text={receipt.date ? M.formatDate(receipt.date) : ''} kind="date" label="Date" {editable} empty="Add the date" onsave={(value) => store.editBill(receipt.id, [{ op: 'head', field: 'date', value }], 'Date saved.')} /></dd></div>{/if}
		{#if receipt.facts?.litres_ml}<div><dt>Petrol</dt><dd>{litres(receipt.facts.litres_ml)}</dd></div>{/if}
		{#if receipt.facts?.rate}<div><dt>Price of a litre</dt><dd>{rs(receipt.facts.rate)}</dd></div>{/if}
		{#if since}
			<div><dt>Since {M.formatDate(since.on)}</dt><dd>{km(since.km_tenths)} km</dd></div>
			{#if since.km_per_litre_tenths}<div><dt>About</dt><dd>{km(since.km_per_litre_tenths)} km a litre</dd></div>{/if}
			<div><dt>Cost for each km</dt><dd>{rs(net / (since.km_tenths / 10))}</dd></div>
		{/if}
	</dl>
	{#if txn && !since && p.trip_sure}<p class="later">With a sure trip value at the fill before this one, the cost for each km shows here.</p>{/if}
</article>

<style>
	.dash { container-type: inline-size; min-width: 0; display: grid; gap: 14px; padding: 12px 12px 18px; border-radius: var(--r-lg); background: var(--surface); box-shadow: inset 0 0 0 1px var(--hairline); }
	p { margin: 0; }
	/* A backlit display is dark in the light theme too. */
	.panel { --lit: oklch(0.86 0.13 195); --unlit: oklch(0.34 0.03 215); display: grid; grid-template-columns: 1fr auto; align-items: center; gap: 6px 16px; padding: 16px 18px 18px; border-radius: var(--r-md); background: oklch(0.2 0.02 220); color: var(--lit); }
	.clock { font-size: 16px; }
	.trip { grid-column: 1 / -1; display: flex; align-items: baseline; justify-content: center; gap: 12px; padding: 6px 0; }
	.trip small, .trip span { font-size: 14px; opacity: 0.85; }
	.trip b { font-size: clamp(44px, 17cqi, 76px); line-height: 1; font-weight: 600; letter-spacing: -0.02em; }
	.fuel { grid-column: 2; grid-row: 1; display: flex; align-items: center; gap: 9px; }
	.bars { display: flex; gap: 3px; }
	.bars i { width: 9px; height: 18px; border-radius: 2px; background: var(--unlit); }
	.bars i.on { background: var(--lit); }
	.odo { grid-column: 1 / -1; font-size: 13px; text-align: center; opacity: 0.85; }
	.none { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 10px 14px; padding: 12px; border-radius: var(--r-md); background: color-mix(in srgb, var(--pending) 12%, transparent); font-size: 14px; }
	.check { display: grid; gap: 10px; padding: 12px; border-radius: var(--r-md); background: color-mix(in srgb, var(--pending) 12%, transparent); }
	.check p { display: flex; align-items: center; gap: 8px; font-size: 13.5px; font-weight: 600; color: var(--pending); }
	.pick { display: flex; flex-wrap: wrap; gap: 8px; }
	.pick button { min-height: 40px; padding: 0 16px; border-radius: var(--r-md); background: var(--raised); font-size: 15px; font-weight: 700; }
	@media (hover: hover) { .pick button:hover { background: var(--chip-hover); } }
	dl { margin: 0; padding: 0 6px; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px 18px; }
	@container (min-width: 520px) { dl { grid-template-columns: repeat(4, auto); } }
	dt { font-size: 12px; color: var(--dim-2); }
	dd { margin: 1px 0 0; font-size: 15px; font-weight: 700; font-variant-numeric: tabular-nums; }
	.later { padding: 0 6px; font-size: 13px; color: var(--dim-2); }
	@media (pointer: coarse) { .pick button { min-height: 46px; } }
</style>
