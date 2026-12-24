<script lang="ts">
	// The date group: month stepper, presets and a first-to-last-day calendar.
	// Shared by the toolbar popover (laptop) and the filter sheet (phone).
	import { fyOf, periodRange } from '#lib/insights.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import RangeCalendar from '#lib/ui/RangeCalendar.svelte';
	import { store, M } from '#lib/store.svelte.ts';

	const f = $derived(store.filter);
	const monthLabel = $derived(
		f.month === '30d' ? 'Last 30 days' : f.month ? M.monthLabel(f.month) : f.from ? M.formatDate(f.from) + (f.to && f.to !== f.from ? ' to ' + M.formatDate(f.to) : '') : 'All time'
	);
	function stepMonth(d: number) {
		const b = store.filterBounds;
		const cur = f.month && f.month !== '30d' ? f.month : store.today.slice(0, 7);
		const next = M.shiftMonth(cur, d);
		if (b?.firstMonth && next < b.firstMonth) return;
		if (b?.lastMonth && next > b.lastMonth) return;
		store.setFilterPart('month', next);
	}
	let calOpen = $state(false);
	const thisMonth = $derived(store.today.slice(0, 7));
	const lastFy = $derived(`FY-${Number(fyOf(store.today).slice(3)) - 1}`);
	const isFy = (fy: string) => !f.month && f.from === periodRange(fy)[0] && f.to === periodRange(fy)[1];
	const isCustom = $derived(!f.month && !!(f.from || f.to) && !isFy(fyOf(store.today)) && !isFy(lastFy));
</script>

<div class="date">
	<div class="stepper" onwheel={(e) => { e.preventDefault(); stepMonth(e.deltaY < 0 ? 1 : -1); }} role="group" aria-label="Month">
		<button aria-label="Previous month" onclick={() => stepMonth(-1)}><Icon name="left" size={16} /></button>
		<span>{monthLabel}</span>
		<button aria-label="Next month" onclick={() => stepMonth(1)}><Icon name="right" size={16} /></button>
	</div>
	<div class="presets">
		<button class:on={!f.month && !f.from && !f.to} onclick={() => store.setFilterPart('month', '')}>All time</button>
		<button class:on={f.month === thisMonth} onclick={() => store.setFilterPart('month', thisMonth)}>This month</button>
		<button class:on={f.month === '30d'} onclick={() => store.setFilterPart('month', '30d')}>30 days</button>
		<button class:on={isFy(fyOf(store.today))} title="April to March" onclick={() => store.showFy(fyOf(store.today))}>This FY</button>
		<button class:on={isFy(lastFy)} onclick={() => store.showFy(lastFy)}>Last FY</button>
		<button class:on={calOpen || isCustom} aria-expanded={calOpen} title="Pick a first and a last day" onclick={() => (calOpen = !calOpen)}>Period…</button>
	</div>
	{#if calOpen || isCustom}
		<RangeCalendar from={f.from || ''} to={f.to || ''} today={store.today} onchange={(a, b) => { store.setFilterPart('month', ''); store.setPeriod(a, b); }} ondone={() => (calOpen = false)} />
	{/if}
</div>

<style>
	.date {
		display: grid;
		gap: 10px;
	}
	.stepper {
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: 4px;
		border-radius: var(--r-lg);
		background: var(--chip);
		font-weight: 650;
	}
	.stepper button {
		display: inline-grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border-radius: var(--r-md);
	}
	@media (hover: hover) { .stepper button:hover {
		background: var(--fill-hover);
	} }
	.presets {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.presets button {
		min-height: 32px;
		padding: 0 12px;
		border-radius: var(--r-pill);
		background: var(--chip);
		font-size: 13px;
		font-weight: 600;
		color: var(--dim-1);
	}
	@media (hover: hover) { .presets button:hover {
		background: var(--fill-hover);
	} }
	.presets button.on {
		background: var(--accent);
		color: var(--bg);
	}
</style>
