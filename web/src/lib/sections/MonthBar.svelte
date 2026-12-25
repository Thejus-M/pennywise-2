<script lang="ts">
	// The months of the list in one strip, newest first. One tap shows one month.
	import { tick, untrack } from 'svelte';
	import { store, M } from '#lib/store.svelte.ts';
	let { onpick }: { onpick?: () => void } = $props();
	const months = $derived.by(() => {
		const b = store.filterBounds;
		const now = store.today.slice(0, 7);
		const last = b?.lastMonth > now ? b.lastMonth : now;
		const first = b?.firstMonth || now;
		const out: string[] = [];
		for (let m = last; m >= first && out.length < 600; m = M.shiftMonth(m, -1)) out.push(m);
		return out;
	});
	const NAMES = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
	const year = $derived(store.today.slice(0, 4));
	const all = $derived(!store.filter.month && !store.filter.from && !store.filter.to);
	let strip = $state<HTMLElement>();
	// The month that is on stays in view.
	$effect(() => {
		void [store.filter.month, months.length];
		untrack(async () => {
			await tick();
			const el = strip?.querySelector<HTMLElement>('[aria-pressed="true"]');
			if (el && strip) strip.scrollLeft = el.offsetLeft - (strip.clientWidth - el.offsetWidth) / 2;
		});
	});
	const pick = (m: string) => {
		store.pickMonth(m);
		onpick?.();
	};
</script>

<div class="months" bind:this={strip} role="group" aria-label="Month">
	<button type="button" aria-pressed={all} onclick={() => pick('')}>All</button>
	{#each months as m (m)}
		<button type="button" aria-pressed={store.filter.month === m} aria-label={M.monthLabel(m)} onclick={() => pick(m)}>{NAMES[Number(m.slice(5)) - 1]}{#if m.slice(0, 4) !== year}<small>{m.slice(0, 4)}</small>{/if}</button>
	{/each}
</div>

<style>
	.months { position: relative; display: flex; gap: 2px; min-width: 0; overflow-x: auto; scrollbar-width: none; overscroll-behavior-x: contain; }
	.months::-webkit-scrollbar { display: none; }
	button { flex: none; display: inline-flex; align-items: baseline; justify-content: center; gap: 4px; min-width: 48px; height: var(--ctl); padding: 0 12px; line-height: var(--ctl); border-radius: var(--r-md); color: var(--dim-2); font-size: 14px; font-weight: 600; transition: background-color 120ms var(--ease), color 120ms var(--ease); }
	small { font-size: 11px; font-weight: 500; }
	button[aria-pressed='true'] { background: var(--accent-container); color: var(--accent-text); }
	button:active { background: var(--fill-pressed); }
	@media (hover: hover) { button:hover:not([aria-pressed='true']) { background: var(--fill-hover); } }
</style>
