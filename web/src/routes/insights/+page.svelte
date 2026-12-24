<script lang="ts">
	// Phones and tablets: where the money went in one period. The switch stays on
	// top, because every card goes by it. Big screens have these cards on Home.
	import { goto } from '$app/navigation';
	import { store } from '#lib/store.svelte.ts';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import KpiStrip from '#lib/home/KpiStrip.svelte';
	import PeriodSwitch from '#lib/home/PeriodSwitch.svelte';
	import SpendingCard from '#lib/home/SpendingCard.svelte';
	import CategoriesCard from '#lib/home/CategoriesCard.svelte';
	import TopPayees from '#lib/home/TopPayees.svelte';
	import HomeState from '#lib/home/HomeState.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';

	$effect(() => {
		if (store.wide) goto('/', { replace: true });
	});
</script>

<main class="feed">
	<PageHeader title="Insights" back="" />
	{#if store.snap ? !store.transactions.length && !store.partial && !store.failed.length && store.banks.length > 0 : store.offline || store.refreshError}
		<HomeState />
	{:else if store.snap}
		<div class="switch"><PeriodSwitch /></div>
		<div class="stagger-in" style="--i: 0"><KpiStrip now={false} /></div>
		<div class="stagger-in" style="--i: 1"><SpendingCard /></div>
		<div class="two">
			<div class="stagger-in" style="--i: 2"><CategoriesCard limit={12} /></div>
			<div class="stagger-in" style="--i: 3"><TopPayees limit={10} /></div>
		</div>
	{:else}
		<Skeleton kind="kpi" rows={4} />
		<Skeleton height={200} />
		<Skeleton rows={8} />
		<Skeleton rows={6} />
	{/if}
</main>

<style>
	.feed {
		width: min(100%, 560px);
		margin: 0 auto;
		padding: max(12px, env(safe-area-inset-top)) 12px 24px;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 12px;
	}
	.switch {
		position: sticky;
		top: env(safe-area-inset-top);
		z-index: 5;
		margin: 0 -12px;
		padding: 4px 12px;
		background: var(--bg);
	}
	.two { display: grid; grid-template-columns: minmax(0, 1fr); gap: 12px; align-items: start; }
	@media (min-width: 700px) {
		.feed { width: min(100%, 860px); }
		.two { grid-template-columns: repeat(2, minmax(0, 1fr)); }
	}
</style>
