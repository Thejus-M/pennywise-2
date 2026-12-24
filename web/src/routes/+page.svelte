<script lang="ts">
	import TripBanner from '#lib/trips/TripBanner.svelte';
	import { firstTime } from '#lib/motion.ts';
	// Home. Big screens: a dense dashboard (KPI strip, then tables).
	// Phones: the single-column feed (summary, bank chips, bills, recent).
	import { store } from '#lib/store.svelte.ts';
	import Header from '#lib/sections/Header.svelte';
	import Top from '#lib/sections/Top.svelte';
	import Recent from '#lib/sections/Recent.svelte';
	import PhoneBills from '#lib/sections/PhoneBills.svelte';
	import KpiStrip from '#lib/home/KpiStrip.svelte';
	import SpendingCard from '#lib/home/SpendingCard.svelte';
	import BillsCard from '#lib/home/BillsCard.svelte';
	import AccountsCard from '#lib/home/AccountsCard.svelte';
	import CategoriesCard from '#lib/home/CategoriesCard.svelte';
	import TopPayees from '#lib/home/TopPayees.svelte';
	import RecentCard from '#lib/home/RecentCard.svelte';
	import ArrivingCard from '#lib/home/ArrivingCard.svelte';
	import HomeState from '#lib/home/HomeState.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';

	import { goto } from '$app/navigation';

	// Motion: the cards rise in turn the first time data is shown.
	const intro = $derived(!!store.snap && firstTime('home-cards'));

	function keys(e: KeyboardEvent) {
		const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
		if (e.key === 'r' && !typing && !e.ctrlKey && !e.metaKey && !e.altKey && store.toReview > 0) {
			e.preventDefault();
			store.startReview();
			goto('/transactions');
			return;
		}
		if (store.wide) return;
		if ((e.key === '/' && !typing) || (e.key === 'f' && (e.ctrlKey || e.metaKey))) {
			e.preventDefault();
			void goto('/transactions').then(() => document.querySelector<HTMLInputElement>('main input[type=search], main [aria-label^="Search"]')?.focus());
		}
	}
</script>

<svelte:window onkeydown={keys} />
<svelte:head><title>pennywise</title></svelte:head>

{#if store.snap ? !store.transactions.length && !store.partial && !store.failed.length && store.banks.length > 0 : store.offline || store.refreshError}
	<main class={store.wide ? 'home' : 'feed'}>
		{#if !store.wide}<Header />{/if}
		<HomeState />
	</main>
{:else if !store.snap}
	<main class={store.wide ? 'home' : 'feed'}>
		{#if !store.wide}<Header />{/if}
		<Skeleton kind="kpi" rows={store.wide ? 8 : 2} />
		<div class={store.wide ? 'sk-grid' : 'sk-col'}>
			<Skeleton height={store.wide ? 260 : 180} />
			<Skeleton rows={4} />
			<Skeleton kind="rows" rows={8} />
			<Skeleton rows={6} />
		</div>
	</main>
{:else if store.wide}
	<main class="home">
		<KpiStrip />
		<div class="tb"><TripBanner /></div>
		<ArrivingCard />
		<div class="grid">
			<div class="spend" class:stagger-in={intro} style="--i: 1"><SpendingCard /></div>
			<div class="bills" class:stagger-in={intro} style="--i: 2"><BillsCard /></div>
			<div class="recent" class:stagger-in={intro} style="--i: 3"><RecentCard count={12} /></div>
			<div class="side" class:stagger-in={intro} style="--i: 4">
				<AccountsCard />
				<CategoriesCard limit={7} />
			</div>
			<div class="payees" class:stagger-in={intro} style="--i: 5"><TopPayees limit={7} /></div>
		</div>
	</main>
{:else}
	<main class="feed">
		<Header />
		<div class:stagger-in={intro} style="--i: 0"><Top /></div>
		{#if store.trips.some((t: any) => t.status === 'now')}<TripBanner />{/if}
		<ArrivingCard />
		<div class:stagger-in={intro} style="--i: 1"><PhoneBills /></div>
		{#if !store.trips.some((t: any) => t.status === 'now')}<TripBanner always />{/if}
		<div class:stagger-in={intro} style="--i: 2"><Recent /></div>
	</main>
{/if}

<style>
	.home {
		max-width: var(--page-max);
		margin: 0 auto;
		padding: var(--s-4) 28px var(--s-8);
		display: grid;
		gap: var(--s-3);
	}
	/* 12 columns. Wide: spending (7) + bills (5) / recent (7) + accounts and
	   categories (5) / top payees under recent. Every row is sized by its
	   tallest card, and the side column runs beside two rows. */
	.grid {
		display: grid;
		grid-template-columns: repeat(12, minmax(0, 1fr));
		grid-template-areas:
			'spend spend spend spend spend spend spend bills bills bills bills bills'
			'recent recent recent recent recent recent recent side side side side side'
			'payees payees payees payees payees payees payees side side side side side';
		gap: var(--s-3);
		align-items: start;
	}
	.spend {
		grid-area: spend;
	}
	.bills {
		grid-area: bills;
	}
	.recent {
		grid-area: recent;
	}
	.side {
		grid-area: side;
		display: grid;
		gap: var(--s-3);
	}
	.payees {
		grid-area: payees;
	}
	.spend,
	.bills {
		align-self: stretch;
		display: grid;
	}
	@media (max-width: 1360px) {
		.grid {
			grid-template-areas:
				'spend spend spend spend spend spend spend spend spend spend spend spend'
				'bills bills bills bills bills bills bills bills bills bills bills bills'
				'side side side side side side side side side side side side'
				'recent recent recent recent recent recent recent recent recent recent recent recent'
				'payees payees payees payees payees payees payees payees payees payees payees payees';
		}
	}
	/* Two tables beside each other only when each has room for its columns. */
	@media (min-width: 1040px) and (max-width: 1360px) {
		.side { grid-template-columns: repeat(2, minmax(0, 1fr)); align-items: start; }
	}
	.sk-grid {
		display: grid;
		grid-template-columns: 7fr 5fr;
		gap: var(--s-3);
	}
	.sk-col {
		display: grid;
		gap: 14px;
	}
	.feed {
		width: min(100%, 640px);
		margin: 0 auto;
		padding: max(12px, env(safe-area-inset-top)) 12px calc(48px + env(safe-area-inset-bottom));
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 14px;
	}
	.tb:not(:empty) { margin-top: 12px; }
</style>
