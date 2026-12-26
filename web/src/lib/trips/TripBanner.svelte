<script lang="ts">
	import Icon from '#lib/ui/Icon.svelte';
	import { press } from '#lib/motion.ts';
	// While a trip is on: one slim line on Home, "✈ Goa · day 3 of 7 · ₹2,900 a day left".
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { store, M } from '#lib/store.svelte.ts';
	import { load, save } from '#lib/local.ts';
	// With no trip on: the next one that starts within 30 days. `always` (phone Home): also a later one, else a way to plan one.
	let { always = false }: { always?: boolean } = $props();
	const t = $derived<any>(store.trips.find((x: any) => x.status === 'now') ?? null);
	const next = $derived<any>(!t ? ([...store.trips].filter((x: any) => x.status === 'planned' && (always || x.startsIn <= 30)).sort((a: any, b: any) => a.start.localeCompare(b.start))[0] ?? null) : null);
	// With no trip at all the line only offers one. Closed once, it stays closed on this device.
	let hidden = $state(load('pw.home.notrip') === '1');
	const r = (n: number) => '₹' + M.formatGrouped(Math.abs(Number(n) || 0));
	/** What the trip cost: less than nothing when more came back than was spent. */
	const cost = (n: number) => (Number(n) < 0 ? '-' : '') + r(n);
</script>

{#if t}
	<a class="trip-banner lift-on-hover" class:over={t.overBudget} href="/trips/{t.id}" use:press>
		<span class="p" aria-hidden="true"><Icon name="plane" size={18} /></span>
		<span class="t"><b>{t.name}</b> · day {t.dayOf} of {t.days}</span>
		<span class="v">
			{#if t.budget == null}{cost(t.total)} spent
			{:else if t.overBudget}{r(-t.left)} over budget
			{:else}{r(t.perDayLeft)} a day left{/if}
		</span>
	</a>
{:else if next || (always && !hidden)}
	<div class="line">
	<a class="trip-banner quiet" href={next ? `/trips/${next.id}` : '/trips'}>
		<span class="p" aria-hidden="true"><Icon name="plane" size={18} /></span>
		{#if next}
			<span class="t"><b>{next.name}</b> · {next.startsIn === 1 ? 'tomorrow' : `in ${next.startsIn} days`}</span>
			<span class="v">{next.budget ? r(next.budget) : 'Trips'}</span>
		{:else}
			<span class="t"><b>Trips</b> · plan one, its spending stays together</span>
		{/if}
	</a>
	{#if !next}<button type="button" class="x" aria-label="Hide this line" onclick={() => { hidden = true; save('pw.home.notrip', '1'); }}><Icon name="close" size={16} /></button>{/if}
	</div>
{/if}

<style>
	.trip-banner { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 10px; min-height: 44px; padding: 0 14px; border-radius: var(--r-lg); background: var(--accent-container); color: var(--accent-text); text-decoration: none; font-size: 13px; }
	.trip-banner.quiet { background: var(--surface); color: var(--fg); }
	.trip-banner.quiet .p { color: var(--accent-text); }
	.trip-banner.over { background: var(--debit-container); color: var(--debit); }
	.line { display: flex; border-radius: var(--r-lg); background: var(--surface); }
	.line .trip-banner { flex: 1; min-width: 0; }
	.x { flex: none; display: grid; place-items: center; width: 44px; min-height: 44px; border-radius: var(--r-lg); color: var(--dim-2); }
	.p { font-size: 15px; }
	.t { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.v { font-family: var(--mono); font-weight: 700; }
</style>
