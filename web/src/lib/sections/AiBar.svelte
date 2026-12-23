<script lang="ts">
	// Above the payments list: with the "AI suggested" filter, how many answers
	// wait and one yes for all shown; with only payments that have no category,
	// a way to ask the model about them.
	import { rise, press } from '#lib/motion.ts';
	import { NO_CATEGORY, UNCATEGORIZED } from '#lib/categories.ts';
	import { store } from '#lib/store.svelte.ts';

	const MOST = 500;
	const on = $derived(store.filter.ai === 'only');
	const shown = $derived<string[]>(on ? store.filtered.filter((t: any) => t.ai).map((t: any) => t.id) : []);
	const bare = $derived<string[]>(
		!on && store.snap?.ai?.ready && store.picks.length > 0 && store.picks.every((p) => p.c === NO_CATEGORY || p.c === UNCATEGORIZED)
			? store.filtered.filter((t: any) => !t.ai && !t.transferId && !t.transferSelf && !t.split).map((t: any) => t.id)
			: []
	);
	const asking = $derived(bare.length > 0 && bare.every((id) => store.aiAsking[id]));
	const MANY = 25;
	let sure = $state(false);
	let timer: ReturnType<typeof setTimeout> | undefined;
	function all() {
		clearTimeout(timer);
		if (shown.length > MANY && !sure) {
			sure = true;
			timer = setTimeout(() => (sure = false), 4000);
			return;
		}
		sure = false;
		void store.approveAi(shown.slice(0, MOST));
	}
</script>

{#if on && shown.length}
	<div class="bar" role="status" transition:rise={{ y: -8, duration: 260 }}>
		<span>{shown.length} {shown.length === 1 ? 'answer' : 'answers'} from the AI</span>
		<button class="btn small" use:press onclick={all}>{sure ? `Approve all ${Math.min(shown.length, MOST)}?` : 'Approve all shown'}</button>
	</div>
{:else if bare.length}
	<div class="bar" transition:rise={{ y: -8, duration: 260 }}>
		<span>{bare.length} {bare.length === 1 ? 'payment has' : 'payments have'} no category</span>
		<button class="btn small" use:press disabled={asking} onclick={() => void store.askAi(bare)}>{asking ? 'Asking…' : 'Ask AI'}</button>
	</div>
{/if}

<style>
	.bar { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; padding: 8px 8px 8px 14px; border-radius: var(--r-lg); background: var(--surface); font-size: 14px; font-weight: 600; }
	.btn { min-height: 40px; padding: 0 14px; border-radius: var(--r-md); background: var(--accent-container); color: var(--accent-text); font-size: 13.5px; font-weight: 700; }
	.btn:hover:not(:disabled) { background: color-mix(in srgb, var(--accent) 24%, var(--surface)); }
	@media (pointer: coarse) { .btn { min-height: 44px; } }
</style>
