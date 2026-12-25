<script lang="ts">
	// One vehicle as the instrument it is: a lit display with what each km costs, small lamps only for what waits
	// for the user, and the road: each fill stands where the kilometres put it, as high as it cost.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { grouped, rupees } from '#lib/format.ts';
	import { slide } from 'svelte/transition';
	import { quintOut, reduced } from '#lib/motion.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { openTransaction } from '#lib/open.ts';
	import { store, M } from '#lib/store.svelte.ts';
	import { factsOf, fillsOf, leftOf, iconOf, lineOf, photoOf, type Costs, type Vehicle } from './vehicles.ts';

	let { v, rows, c, bills, onedit }: { v: Vehicle; rows: any[]; c: Costs; bills: (id: string) => any[]; onedit: () => void } = $props();
	const fills = $derived(fillsOf(rows, bills, store.today));
	const others = $derived(rows.filter((t) => !fills.some((f) => f.t === t)));
	const month = $derived(fills.filter((f) => f.t.date.slice(0, 7) === store.today.slice(0, 7)).reduce((n, f) => n + f.net, 0));
	/** The petrol bar of each dashboard photo: what was left in the tank at that moment. */
	const left = $derived(leftOf(fills, v.tank_ml));
	const gauge = $derived(left[0] ?? null);
	/** The road runs from the oldest of the last fills to the newest. */
	const road = $derived(fills.slice(0, 14).reverse());
	const top = $derived(Math.max(1, ...road.map((f) => f.net)));
	const far = $derived(Math.max(1, ...road.map((f) => f.km ?? 0)));
	const due = $derived(fills.filter((f) => f.due && !f.due.late));
	const noDash = $derived(fills[0] && !fills[0].dash && fills.some((f) => f.dash) ? fills[0] : null);
	let open = $state(false);
	const rs = (n: number) => '₹' + M.formatGrouped(n);
	const one = (n: number) => String(Math.round(n * 10) / 10);
	/** The newest fill is what the road shows first. */
	const toEnd = (el: HTMLElement) => { el.scrollLeft = el.scrollWidth; };
</script>

<article class="veh" aria-label={v.name}>
	{#if photoOf(v)}<img class="pic" src={photoOf(v)} alt={v.model || v.name} loading="lazy" />{/if}
	<div class="lcd">
		<header>
			{#if !photoOf(v)}<Icon name={iconOf(v.kind)} size={26} />{/if}
			<div class="nm"><h2>{v.name}</h2>{#if lineOf(v)}<p>{lineOf(v)}</p>{/if}</div>
			<button type="button" class="edit" aria-label="Change {v.name}" title="Change {v.name}" disabled={store.offline} onclick={onedit}><Icon name="pencil" size={16} /></button>
		</header>

		{#if c.perKm !== null}<p class="hero"><b class="num">₹{c.perKm.toFixed(2)}</b><span>for each km</span></p>
		{:else if c.fills}<p class="hero"><b class="num">{rs(c.petrol)}</b><span>for petrol</span></p>
		{:else}<p class="none">Its petrol shows here after the first payment for it.</p>{/if}

		{#if c.fills}
			<dl>
				{#if c.perKm !== null}<div><dt>Petrol in all</dt><dd class="num">{rs(c.petrol)}</dd></div>{/if}
				{#if month}<div><dt>This month</dt><dd class="num">{rs(month)}</dd></div>{/if}
				{#if c.kmPerLitre !== null}<div><dt>With a litre</dt><dd class="num">{one(c.kmPerLitre)} km</dd></div>{/if}
				{#if c.litres}<div><dt>Filled</dt><dd class="num">{one(c.litres)} L</dd></div>{/if}
				{#if c.odometer !== null}<div><dt>Driven in all</dt><dd class="num">{grouped(c.odometer, 0)} km</dd></div>{/if}
				{#if c.other}<div><dt>Other costs</dt><dd class="num">{rs(c.other)}</dd></div>{/if}
			</dl>
		{/if}

		{#if gauge}
			<section class="tank" aria-label="Petrol left in the tank">
				<p><Icon name="fuel" size={16} /><b class="num">{gauge.bars} of {gauge.most}</b> bars left{#if gauge.litres !== null}<span class="num">about {one(gauge.litres)} L</span>{/if}<small>{M.formatDate(gauge.t.date)}</small></p>
				{#if left.length > 1}
					<ul {@attach toEnd}>
						{#each left.slice(0, 14).reverse() as f (f.t.id)}<li><button type="button" onclick={() => openTransaction(f.t.id)} aria-label="{M.formatFullDate(f.t.date)}: {f.bars} of {f.most} bars left">
							<span class="cells">{#each { length: f.most } as _, i (i)}<i class:on={f.most - i <= f.bars} class:low={f.bars <= 1}></i>{/each}</span><small>{M.formatDate(f.t.date).split('-').slice(0, 2).join(' ')}</small>
						</button></li>{/each}
					</ul>
				{/if}
			</section>
		{/if}

		{#if due.length || noDash}
			<ul class="lamps">
				{#if due.length}<li><button type="button" onclick={() => openTransaction(due[0].t.id)}><i></i>{rupees(due.reduce((n, f) => n + (f.due?.amount ?? 0), 0))} should come back from the card</button></li>{/if}
				{#if noDash}<li><button type="button" onclick={() => openTransaction(noDash.t.id)}><i></i>No dashboard photo at the last fill</button></li>{/if}
			</ul>
		{/if}

		{#if road.length > 1}
			<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
			<div class="road" role="group" aria-label="The fills along the road, newest at the right" tabindex="0" {@attach toEnd}>
				{#each road as f, i (f.t.id)}
					{#if i}<span class="gap" style="flex-grow:{f.km ? 0.35 + f.km / far : 0.35}">{#if f.km}<small class="num">{Math.round(f.km)} km</small>{/if}</span>{/if}
					<button type="button" class="post" aria-label="{M.formatFullDate(f.t.date)}, {rs(f.net)}{f.perKm ? `, ₹${f.perKm.toFixed(2)} for each km` : ''}" onclick={() => openTransaction(f.t.id)}>
						<b class="num">{rs(f.net)}</b><i style="height:{Math.round(14 + (f.net / top) * 46)}px"></i><small>{M.formatDate(f.t.date).split('-').slice(0, 2).join(' ')}</small>
					</button>
				{/each}
			</div>
		{/if}
	</div>

	{#if rows.length}
		<button type="button" class="more" aria-expanded={open} onclick={() => (open = !open)}>{open ? 'Hide the payments' : `${rows.length} ${rows.length === 1 ? 'payment' : 'payments'}`}<Icon name={open ? 'up' : 'down'} size={14} /></button>
		{#if open}
			<div class="list" transition:slide={{ duration: reduced() ? 0 : 220, easing: quintOut }}>
				<ul>
					{#each fills.slice(0, 40) as f (f.t.id)}<li><button type="button" class="pay" onclick={() => openTransaction(f.t.id)}>
						<span>{M.formatFullDate(f.t.date)}<small class="num">{[f.litres && `${one(f.litres)} L`, f.km && `${one(f.km)} km`, f.perKm && `₹${f.perKm.toFixed(2)} a km`, f.most && f.bars !== null && `${f.bars} of ${f.most} bars left`, f.t.fuelBack && `${rupees(f.t.fuelBack)} came back`].filter(Boolean).join(' · ')}</small></span><b class="num">{rs(f.net)}</b>
					</button></li>{/each}
					{#each others.slice(0, 30) as t (t.id)}<li><button type="button" class="pay" onclick={() => openTransaction(t.id)}><span>{M.transactionDisplayName(t, store.merchantNames)}<small>{M.formatFullDate(t.date)}</small></span><b class="num">{rs(Math.abs(t.amount))}</b></button></li>{/each}
				</ul>
				{#if v.about || factsOf(v)}<p class="about">{[factsOf(v), v.about].filter(Boolean).join('. ')}{#if v.source_url}{' '}<a href={v.source_url} target="_blank" rel="noreferrer noopener">{v.source_url.includes('commons.wikimedia') ? 'Picture: Wikimedia Commons' : 'From Wikipedia'}</a>{/if}</p>{/if}
			</div>
		{/if}
	{/if}
</article>

<style>
	p, h2, ul, dl, dd { margin: 0; padding: 0; }
	ul { list-style: none; }
	.veh { min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr); overflow: hidden; border-radius: var(--r-lg); background: var(--surface); box-shadow: inset 0 0 0 1px var(--hairline); }
	.pic { width: 100%; aspect-ratio: 2 / 1; object-fit: cover; background: var(--chip); }
	/* A backlit display is dark in the light theme too (the same as PetrolDash). */
	.lcd { --lit: oklch(0.86 0.13 195); --soft: oklch(0.74 0.05 205); --unlit: oklch(0.34 0.03 215); --amber: oklch(0.82 0.15 80); min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; padding: 16px 18px 14px; background: oklch(0.2 0.02 220); color: var(--lit); container-type: inline-size; }
	header { display: flex; align-items: center; gap: 10px; }
	.nm { flex: 1; min-width: 0; }
	h2 { font-size: 16px; font-weight: 700; overflow-wrap: anywhere; color: oklch(0.95 0.02 205); }
	.nm p, dt, small, .hero span, .none { color: var(--soft); font-size: 12.5px; }
	.nm p { overflow-wrap: anywhere; }
	.edit { flex: none; display: grid; place-items: center; width: 40px; height: 40px; margin-right: -8px; border-radius: var(--r-md); color: var(--soft); }
	.tank { min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; }
	.tank p { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 8px; font-size: 14px; }
	.tank p b { font-size: 16px; }
	.tank p span { color: var(--soft); }
	.tank p small { margin-left: auto; }
	.tank ul { display: flex; gap: 4px; margin: 0 -6px; overflow-x: auto; scrollbar-width: none; overscroll-behavior-x: contain; }
	.tank li { flex: none; }
	.tank button { display: grid; justify-items: center; gap: 4px; min-width: 52px; padding: 6px 4px 2px; border-radius: var(--r-sm); color: var(--lit); }
	.tank button:active { background: var(--unlit); }
	/* The gauge as a tank: it fills from the bottom. */
	.cells { display: grid; gap: 2px; width: 24px; height: 44px; }
	.cells i { border-radius: 2px; background: var(--unlit); }
	.cells i.on { background: var(--lit); }
	.cells i.on.low { background: var(--amber); }
	.hero { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: center; gap: 0 12px; }
	.hero b { font-size: clamp(44px, 16cqi, 72px); line-height: 1.05; font-weight: 600; letter-spacing: -0.02em; }
	.hero span { font-size: 14px; }
	.none { padding: 8px 0 12px; font-size: 14px; }
	dl { display: grid; grid-template-columns: repeat(auto-fit, minmax(96px, 1fr)); gap: 12px 16px; }
	dd { font-size: 16px; font-weight: 700; }
	.lamps { display: flex; flex-wrap: wrap; gap: 0 16px; }
	.lamps button { display: inline-flex; align-items: center; gap: 8px; min-height: 44px; color: var(--amber); font-size: 13.5px; font-weight: 600; text-align: left; }
	.lamps i { flex: none; width: 9px; height: 9px; border-radius: 50%; background: var(--amber); }
	.road { display: flex; align-items: flex-end; overflow-x: auto; margin: 0 -18px; padding: 6px 14px 4px; scrollbar-width: none; overscroll-behavior-x: contain; }
	.road:focus-visible { outline-offset: -3px; }
	.gap { flex: 1 0 34px; position: relative; height: 24px; text-align: center; }
	/* The line of the road runs under the posts, through the height of their feet. */
	.gap::after { content: ''; position: absolute; left: -14px; right: -14px; top: 4px; border-top: 2px dashed var(--unlit); }
	.gap small { position: absolute; left: 50%; bottom: 25px; translate: -50% 0; white-space: nowrap; font-size: 11.5px; }
	.post { flex: none; display: grid; justify-items: center; gap: 3px; min-width: 52px; padding: 4px 2px 0; border-radius: var(--r-sm); color: var(--lit); }
	.post b { font-size: 13px; }
	.post i { width: 10px; border-radius: 4px 4px 0 0; background: var(--lit); }
	.post small { line-height: 18px; white-space: nowrap; }
	.post:active, .edit:active { background: var(--unlit); }
	.more { display: flex; align-items: center; justify-content: center; gap: 6px; min-height: 46px; color: var(--dim-1); font-size: 13.5px; font-weight: 600; }
	.list { padding: 0 12px 12px; }
	.pay { display: flex; justify-content: space-between; align-items: center; gap: 12px; width: 100%; min-height: 48px; padding: 4px 6px; border-radius: var(--r-md); text-align: left; font-size: 14.5px; }
	.pay span { min-width: 0; display: grid; overflow-wrap: anywhere; }
	.pay small { color: var(--dim-2); }
	.pay:active { background: var(--fill-pressed); }
	.about { padding: 8px 6px 0; color: var(--dim-2); font-size: 13px; line-height: 1.45; }
	.about a { color: var(--accent-text); font-weight: 600; }
	@media (hover: hover) { .pay:hover { background: var(--fill-hover); } .tank button:hover { background: var(--unlit); } .post:hover, .edit:hover { background: var(--unlit); } }
	@media (pointer: coarse) { .edit { width: 44px; height: 44px; } }
</style>
