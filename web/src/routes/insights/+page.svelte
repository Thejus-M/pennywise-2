<script lang="ts">
	// Phone dashboards: every Home card from the big-screen layout, in one
	// column. Big screens already show these on Home, so they go there.
	import { goto } from '$app/navigation';
	import { store } from '#lib/store.svelte.ts';
	import Header from '#lib/sections/Header.svelte';
	import KpiStrip from '#lib/home/KpiStrip.svelte';
	import SpendingCard from '#lib/home/SpendingCard.svelte';
	import AccountsCard from '#lib/home/AccountsCard.svelte';
	import CategoriesCard from '#lib/home/CategoriesCard.svelte';
	import TopPayees from '#lib/home/TopPayees.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';

	$effect(() => {
		if (store.wide) goto('/', { replaceState: true });
	});
</script>

<svelte:head><title>Insights · pennywise</title></svelte:head>

<main class="feed">
	<Header />
	<h1>Insights</h1>
	{#if store.snap}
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
		gap: 12px;
	}
	h1 {
		margin: 4px 4px 0;
		font-size: 24px;
		font-weight: 700;
	}
</style>
