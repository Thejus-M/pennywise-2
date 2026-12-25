<script lang="ts">
	// The review run: how far it is, and what moves it on. A category pick in the open payment moves on too.
	// On a phone it stands over the tab bar, where the thumb is.
	import Button from '#lib/ui/Button.svelte';
	import { store } from '#lib/store.svelte.ts';
	import { rise } from '#lib/motion.ts';
	const total = $derived(store.reviewDone + store.reviewLeft);
</script>

{#if store.reviewRun}
	<div class="bar" transition:rise={{ y: store.wide ? -8 : 8, duration: 200 }}>
		<span class="what" role="status"><b>Review</b> {Math.min(store.reviewDone + store.reviewSkips + 1, total)} of {total}</span>
		<span class="acts">
			<Button kind="quiet" title="Esc" onclick={() => store.stopReview()}>Stop</Button>
			<Button title="S" onclick={() => store.skipReview()}>Skip</Button>
			<Button kind="tonal" title="R" disabled={!store.openId} onclick={() => store.reviewNext(store.openId ?? undefined)}>{store.cashewTracks ? 'Next' : 'Reviewed'}</Button>
		</span>
	</div>
{/if}

<style>
	.bar { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; padding: 8px 8px 8px 14px; border-radius: var(--r-lg); background: var(--raised); font-size: 14px; }
	.what { font-variant-numeric: tabular-nums; }
	.acts { display: flex; gap: 6px; }
	@media (max-width: 899px) {
		.bar { position: fixed; z-index: var(--z-tabbar); left: 50%; translate: -50% 0; bottom: calc(68px + var(--dock-h, 0px) + env(safe-area-inset-bottom)); width: min(calc(100vw - 24px), 560px); box-shadow: var(--elev); }
	}
	@media (max-width: 359px) { .what b { display: none; } }
</style>
