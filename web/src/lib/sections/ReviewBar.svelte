<script lang="ts">
	import { rise } from '#lib/motion.ts';
	// The review run bar (TR2): how many rows are left, and the actions that
	// move on. A category pick in the open row also moves on.
	import { store } from '#lib/store.svelte.ts';
	import { press } from '#lib/motion.ts';
</script>

{#if store.reviewRun}
	<div class="bar" role="status" transition:rise={{ y: -8, duration: 260 }}>
		<span class="what"><b>Review run</b> · {store.reviewLeft} left</span>
		<span class="acts">
			<button class="btn small" use:press disabled={!store.openId} onclick={() => store.reviewNext(store.openId ?? undefined)}>{store.cashewTracks ? 'Next' : 'Mark reviewed'}</button>
			<button class="btn small ghost" use:press onclick={() => store.skipReview()}>Skip</button>
			<button class="btn small ghost" use:press onclick={() => store.stopReview()}>Stop</button>
		</span>
	</div>
{/if}

<style>
	.bar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		flex-wrap: wrap;
		gap: 8px;
		padding: 8px 12px;
		border-radius: var(--r-lg);
		background: var(--accent-container);
		color: var(--accent-text);
		font-size: 14px;
	}
	.acts {
		display: flex;
		gap: 6px;
	}
	.btn {
		min-height: 40px;
	}
</style>
