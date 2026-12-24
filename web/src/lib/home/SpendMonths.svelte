<script lang="ts">
	// A year or a range: one bar for each month. A press opens the month.
	import { store, M } from '#lib/store.svelte.ts';
	import { monthBars, monthName, shortRupees } from '#lib/insights.ts';

	let { intro = false }: { intro?: boolean } = $props();
	const bars = $derived(monthBars(store.transactions, store.homeMonth, store.today));
	const last = $derived(bars.findLastIndex((b) => !b.future));
	const max = $derived(Math.max(1, ...bars.map((b) => b.spent)));
	const rupees = (v: number) => '₹' + M.formatGrouped(v);
	// More than a year scrolls sideways and starts at the newest month.
	let box = $state<HTMLElement>();
	$effect(() => {
		void bars.length;
		if (box) box.scrollLeft = box.scrollWidth;
	});
</script>

<div class="months" class:intro class:long={bars.length > 12} class:few={bars.length < 5} role="group" aria-label="Spend per month" bind:this={box} style="--n: {bars.length}">
	{#each bars as b, i (b.ym)}
		<button style="--i: {i}" class="mbar" class:none={!b.spent} class:second={(last - i) % 2 === 1} disabled={b.future} title="{monthName(b.ym)}: {rupees(b.spent)}" aria-label="{monthName(b.ym)}{b.days ? ', days ' + b.days : ''}, spent {rupees(b.spent)}" onclick={() => (store.homeMonth = b.ym)}>
			<span class="col"><span class="amt num">{b.future ? '' : b.spent ? shortRupees(b.spent) : '–'}</span>{#if b.spent > 0}<span class="bar" style="height: {Math.max(2, (b.spent / max) * 100)}%"></span>{/if}</span>
			<span class="mn">{b.name}{#if b.days}<small>{b.days}</small>{/if}</span>
		</button>
	{/each}
</div>

<style>
	.months { container: months / inline-size; display: grid; grid-template-columns: repeat(var(--n), minmax(0, 1fr)); gap: 4px; height: 184px; }
	.months.few { grid-template-columns: repeat(var(--n), minmax(0, 120px)); }
	.months.long { grid-template-columns: repeat(var(--n), 44px); overflow-x: auto; overscroll-behavior-x: contain; }
	.mbar { display: grid; grid-template-rows: minmax(0, 1fr) auto; gap: 6px; min-width: 0; padding: 0; border: 0; border-radius: var(--r-sm); background: none; color: var(--dim-2); font-size: 11px; }
	/* The amount stands on its bar; both share the height. */
	.col { display: flex; flex-direction: column; justify-content: flex-end; align-items: center; gap: 4px; min-height: 0; padding-top: 18px; border-bottom: 1px solid var(--sep); }
	.amt { flex: none; margin-top: -18px; font-family: inherit; font-size: 11px; line-height: 14px; letter-spacing: -0.03em; white-space: nowrap; color: var(--dim-1); }
	.bar { flex: 0 1 auto; width: min(24px, 70%); border-radius: 4px 4px 0 0; background: var(--accent); }
	.none .amt { color: var(--dim-3); }
	.mn { display: grid; min-height: 30px; align-content: start; }
	.mn small { font-size: 11px; color: var(--dim-3); white-space: nowrap; }
	.mbar:disabled { opacity: 0.6; }
	@media (hover: hover) { .mbar:hover:not(:disabled) { background: var(--fill-hover); } }
	/* Twelve months in 320 px: each second amount, from the newest month back; the title and the month itself say them all. */
	@container months (max-width: 380px) { .months:not(.few):not(.long) .mbar.second .amt { visibility: hidden; } }
	.intro .bar { animation: grow 480ms var(--ease-out) both; animation-delay: calc(var(--i) * 40ms); transform-origin: 50% 100%; }
	@keyframes grow { from { transform: scaleY(0); } }
</style>
