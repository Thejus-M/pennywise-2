<script lang="ts">
	// Phone Home: the newest payments, or the ones to review. A short look: the search, the filters and the
	// whole list are on Transactions. It reads all payments, so a filter from another page never shows here.
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import TxnList from './TxnList.svelte';
	import SelectBar from './SelectBar.svelte';

	const COUNT = 12;
	let tab = $state<'all' | 'review'>('all');
	const waiting = $derived(store.transactions.filter((t: any) => !t.tracked && !t.accountClosed));
	const shown = $derived(M.collapseTransfers(tab === 'review' ? waiting : store.transactions, store.snap?.transfers ?? [], store.transactions).slice(0, COUNT));
	const rows = $derived(M.flattenGroups(M.groupByDate(shown, store.today)));
	function start() {
		store.startReview();
		void goto('/transactions');
	}
	function all() {
		if (tab === 'review') store.showReview();
		void goto('/transactions');
	}
</script>

<section class="recent" aria-label="Newest payments">
	<div class="head">
		<Segment title tabs label="Newest payments or the ones to review" value={tab} onpick={(v) => (tab = v)} options={[{ id: 'all', label: 'Recent' }, { id: 'review', label: 'To review', count: waiting.length }]} />
		{#if store.cashewTracks}<Button small disabled={store.cashewSyncing !== null} onclick={() => store.cashewSync()}>{store.cashewSyncing !== null ? 'Syncing…' : 'Sync now'}</Button>
		{:else if tab === 'review' && waiting.length}<Button kind="tonal" small onclick={start}>Start</Button>{/if}
	</div>
	{#if rows.length}
		<TxnList {rows} />
		<Button kind="quiet" onclick={all}>{tab === 'review' ? `All ${waiting.length} to review` : 'All payments'}</Button>
	{:else}
		<EmptyState title={tab === 'review' ? 'Nothing to review' : 'No payments yet'} text={tab === 'review' ? 'Every payment is checked.' : ''} />
	{/if}
	<SelectBar all={false} />
</section>

<style>
	.recent { display: grid; gap: 10px; }
	.head { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 44px; }
</style>
