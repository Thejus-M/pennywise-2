<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	// A run of the local model ended with answers the user has not seen: one line
	// above the page, which moves down for it (nothing is covered). Review opens the payments with only those; Later puts the
	// card away until there are newer ones.
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { collapse } from '#lib/motion.ts';
	import { store } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';

	const fresh = $derived(Number(store.snap?.ai?.fresh) || 0);
	// Only on the two pages about payments: the other pages stay free of it.
	const here = $derived(page.url.pathname === '/' || page.url.pathname === '/transactions');
	const show = $derived(here && fresh > 0 && !store.aiRun && store.aiWaiting.length > 0 && store.filter.ai !== 'only' && !store.viewerId && !store.offline);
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
	<div class="aicard" role="status" transition:collapse>
		<span class="text"><Icon name="sparkle" size={18} /><span class="long">{text}</span><span class="few">{n(filed + changes, 'AI answer', 'AI answers')} to check</span></span>
		<span class="acts">
			<Button kind="tonal" onclick={review}>Review</Button>
			{#if store.wide}<Button onclick={() => store.aiSeen()}>Later</Button>{:else}<IconBtn icon="close" label="Later" tip="left" onclick={() => store.aiSeen()} />{/if}
		</span>
	</div>
{/if}

<style>
	.aicard {
		margin: 12px auto 0;
		width: calc(100% - 2 * var(--page-pad));
		max-width: calc(var(--page-max) - 2 * var(--page-pad));
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
		padding: 6px 6px 6px 14px;
		border-radius: var(--r-lg);
		background: var(--surface);
		border: 1px solid var(--hairline);
		font-size: 14px;
		font-weight: 650;
	}
	.text { display: inline-flex; align-items: center; gap: 10px; min-width: 0; }
	.text :global(svg) { flex: none; color: var(--accent-text); }
	.few { display: none; }
	@media (max-width: 599px) { .long { display: none; } .few { display: inline; } }
	.acts { display: flex; flex: none; align-items: center; gap: 4px; }
</style>
