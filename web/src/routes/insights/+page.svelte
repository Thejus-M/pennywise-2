<script lang="ts">
	// Phone dashboards: every Home card from the big-screen layout, in one
	// column. Big screens already show these on Home, so they go there.
	import { goto } from '$app/navigation';
	import { store } from '#lib/store.svelte.ts';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import KpiStrip from '#lib/home/KpiStrip.svelte';
	import SpendingCard from '#lib/home/SpendingCard.svelte';
	import AccountsCard from '#lib/home/AccountsCard.svelte';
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
		<div class="stagger-in" style="--i: 0"><KpiStrip /></div>
		<div class="stagger-in" style="--i: 1"><SpendingCard /></div>
		<div class="stagger-in" style="--i: 2"><CategoriesCard limit={12} /></div>
		<div class="stagger-in" style="--i: 3"><TopPayees limit={10} /></div>
		<div class="stagger-in" style="--i: 4"><AccountsCard /></div>
	{:else}
		<Skeleton kind="kpi" rows={8} />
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
</style>
