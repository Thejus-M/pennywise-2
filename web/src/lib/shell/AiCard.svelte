<script lang="ts">
	// A run of the local model ended with answers the user has not seen: a card on
	// top of any page. Review opens the payments with only those; Later puts the
	// card away until there are newer ones.
	import { goto } from '$app/navigation';
	import { rise } from '#lib/motion.ts';
	import { store } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';

	const fresh = $derived(Number(store.snap?.ai?.fresh) || 0);
	const show = $derived(fresh > 0 && !store.aiRun && store.aiWaiting.length > 0 && store.filter.ai !== 'only' && !store.viewerId && !store.offline);
	const filed = $derived(store.aiWaiting.filter((t: any) => !t.ai.change).length);
	const changes = $derived(store.aiWaiting.length - filed);
	const n = (x: number, one: string, many: string) => `${x} ${x === 1 ? one : many}`;
	const text = $derived(
		filed && changes
			? `AI filed ${n(filed, 'payment', 'payments')} and suggests ${n(changes, 'change', 'changes')}`
			: filed
				? `AI filed ${n(filed, 'payment', 'payments')}`
				: `AI suggests ${n(changes, 'category change', 'category changes')}`
	);
	function review() {
		store.showAi();
		void goto('/transactions?ai=only');
	}
</script>

{#if show}
	<div class="aicard" role="status" transition:rise={{ y: -14, duration: 320 }}>
		<span class="text"><Icon name="sparkle" size={18} /><span>{text}</span></span>
		<span class="acts">
			<button type="button" class="btn go" onclick={review}>Review</button>
			<button type="button" class="btn" onclick={() => store.aiSeen()}>Later</button>
		</span>
	</div>
{/if}

<style>
	.aicard {
		position: fixed;
		z-index: 60;
		top: calc(10px + env(safe-area-inset-top));
		left: 0;
		right: 0;
		margin-inline: auto;
		width: fit-content;
		max-width: calc(100vw - 24px);
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 8px 16px;
		padding: 8px 8px 8px 16px;
		border-radius: var(--r-lg);
		background: var(--raised);
		border: 1px solid var(--border-normal);
		box-shadow: 0 10px 30px rgb(0 0 0 / 0.35);
		font-size: 14.5px;
		font-weight: 650;
	}
	.text { display: inline-flex; align-items: center; gap: 10px; min-width: 0; }
	.text :global(svg) { flex: none; color: var(--accent-text); }
	.acts { display: flex; gap: 6px; margin-left: auto; }
	.btn { min-height: 40px; padding: 0 14px; border-radius: var(--r-md); background: var(--chip); color: var(--fg); font-size: 14px; font-weight: 700; }
	.btn:hover { background: var(--chip-hover); }
	.btn.go { background: var(--accent); color: var(--on-accent); }
	@media (pointer: coarse) { .btn { min-height: 44px; } }
</style>
