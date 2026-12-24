<script lang="ts">
	// Phone feed: RECENT header, selection, search and filters, then the
	// virtual list scrolling with the page. FEATURES §6, §9, §12.
	import { goto } from '$app/navigation';
	import { store } from '#lib/store.svelte.ts';
	import FilterBar from './FilterBar.svelte';
	import TxnList from './TxnList.svelte';
	import SelectBar from './SelectBar.svelte';

	let { searchEl = $bindable() }: { searchEl?: HTMLInputElement } = $props();
</script>

<section class="recent" aria-label="Recent transactions">
	<div class="head">
		<h2>Recent</h2>
		{#if store.refreshError}
			<span class="warn" title={store.refreshError}>not refreshed</span>
		{:else if store.toReview > 0}
			<button class="review" onclick={() => store.setFilterPart('tracked', store.filter.tracked === 'untracked' ? 'any' : 'untracked')}>
				{store.toReview} {store.cashewTracks ? 'not in Cashew yet' : 'to review'}
			</button>
			{#if store.cashewTracks}<button class="review" disabled={store.cashewSyncing !== null} onclick={() => store.cashewSync()}>{store.cashewSyncing !== null ? 'Syncing…' : 'Sync now'}</button>{/if}
			{#if !store.cashewTracks}<button class="review" onclick={() => { store.startReview(); goto('/transactions'); }}>Start review</button>{/if}
		{/if}
		<span class="spacer"></span>
		<button class="icon" class:on={store.selectionMode} title={store.selectionMode ? 'Done selecting' : 'Select'} aria-pressed={store.selectionMode} onclick={() => (store.selectionMode ? store.endSelect() : (store.selectionMode = true))}>
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 12l5 5L20 6" /></svg>
			<span class="lbl">{store.selectionMode ? 'Done' : 'Select'}</span>
		</button>
	</div>

	<FilterBar bind:searchEl />
	<TxnList rows={store.rows} />
	<SelectBar />
</section>

<style>
	.recent {
		display: grid;
		gap: 10px;
	}
	.head {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 10px;
		padding: 4px 4px 0;
	}
	h2 {
		margin: 0;
		font-size: 20px;
		font-weight: 700;
	}
	.review {
		white-space: nowrap;
		padding: 4px 10px;
		border-radius: var(--r-md);
		background: var(--accent-container);
		color: var(--accent-text);
		font-size: 13px;
		font-weight: 700;
	}
	.warn {
		font-size: 13px;
		color: var(--debit);
		font-weight: 600;
	}
	.spacer {
		flex: 1;
	}
	.icon {
		height: 44px;
		padding: 0 12px;
		border-radius: var(--r-lg);
		display: inline-flex;
		align-items: center;
		gap: 6px;
		color: var(--dim-1);
		font-size: 14px;
		font-weight: 600;
	}
	.icon.on {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.icon svg {
		width: 20px;
		height: 20px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
</style>
