<script lang="ts">
	// Search and the filters of the bill list, each with its icon and count.
	// Phone: the search is an icon that opens over the row.
	import { tick } from 'svelte';
	import Icon, { type IconName } from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import { press } from '#lib/motion.ts';
	import type { Filter } from './bill-list.ts';

	let { filter = $bindable(), q = $bindable(), counts, wide, grid = false, ongrid }: { filter: Filter; q: string; counts: Record<Filter, number>; wide: boolean; grid?: boolean; ongrid?: (on: boolean) => void } = $props();

	const main: [Filter, string, IconName][] = [
		['link', 'To link', 'link'],
		['arriving', 'Arriving', 'truck'],
		['owed', 'Owed to me', 'users'],
		['nocat', 'No category', 'tag'],
		['date', 'Which date?', 'calendar'],
		['all', 'All', 'receipt']
	];
	const rest: [Filter, string, IconName][] = [
		['linked', 'Linked', 'check'],
		['cash', 'Cash', 'cash'],
		['ignored', 'Not bills', 'ban']
	];
	let more = $state(false);
	let searching = $state(false);
	let field = $state<HTMLInputElement>();
	// A filter with nothing in it is not offered, unless it is the one that is on.
	const shown = $derived([...main.filter(([f]) => f === 'all' || f === 'link' || counts[f] || filter === f), ...rest.filter(([f]) => filter === f || (more && counts[f]))]);
	const hidden = $derived(rest.some(([f]) => counts[f] && filter !== f));
	export async function search() {
		searching = true;
		await tick();
		field?.focus();
	}
	function leave() {
		q = '';
		searching = false;
	}
</script>

<div class="bar" class:wide>
	{#if wide || searching}
		<label class="search">
			<Icon name="search" size={16} />
			<input bind:this={field} bind:value={q} type="search" placeholder="Shop, item or person" aria-label="Search bills" onkeydown={(e) => { if (e.key === 'Escape') { leave(); field?.blur(); } }} />
			{#if q || !wide}<button type="button" aria-label="Clear the search" onclick={leave}><Icon name="close" size={15} /></button>{/if}
		</label>
	{/if}
	{#if wide || !searching}
		{#if !wide}<IconBtn icon="search" label="Search" tip="end" onclick={search} />{/if}
		<div class="chips" role="group" aria-label="Show">
			{#each shown as [f, label, icon] (f)}
				<button type="button" class="chip" aria-pressed={filter === f} use:press onclick={() => (filter = f)}><Icon name={icon} size={15} />{label}<span class="n num">{counts[f]}</span></button>
			{/each}
			{#if hidden}<button type="button" class="chip" aria-expanded={more} aria-label={more ? 'Fewer filters' : 'More filters'} title={more ? 'Fewer filters' : 'More filters'} onclick={() => (more = !more)}><Icon name={more ? 'left' : 'more'} size={16} /></button>{/if}
		</div>
		{#if ongrid}<IconBtn icon={grid ? 'list' : 'grid'} label={grid ? 'Show as a list' : 'Show the pictures'} tip="left" onclick={() => ongrid(!grid)} />{/if}
	{/if}
</div>

<style>
	.bar { display: flex; align-items: center; gap: 6px; min-height: 44px; min-width: 0; }
	.bar.wide { gap: 14px; flex-wrap: wrap; }
	.search { flex: 1; display: flex; align-items: center; gap: 9px; height: 44px; padding: 0 6px 0 14px; border-radius: var(--r-md); background: var(--raised); color: var(--dim-2); }
	.wide .search { flex: 0 1 300px; height: 38px; }
	.search:focus-within { box-shadow: inset 0 0 0 1.5px var(--accent); }
	.search input { flex: 1; min-width: 0; height: 100%; padding: 0; border: 0; background: none; font-size: 14px; color: var(--fg); outline: none; }
	.search input::-webkit-search-cancel-button { display: none; }
	.search button { width: 32px; height: 32px; display: grid; place-items: center; border-radius: var(--r-sm); }
	@media (hover: hover) { .search button:hover { background: var(--fill-hover); } }
	.chips { display: flex; gap: 6px; min-width: 0; overflow-x: auto; scrollbar-width: none; }
	/* Room for the touch area of the chips, which the scroll would cut. */
	.bar:not(.wide) .chips { padding-block: 5px; margin-block: -5px; }
	.wide .chips { flex-wrap: wrap; overflow: visible; }
	/* The side with more chips fades out, so a cut chip reads as "scroll". */
	@property --fade-l { syntax: '<length>'; inherits: false; initial-value: 0px; }
	@property --fade-r { syntax: '<length>'; inherits: false; initial-value: 0px; }
	@supports (animation-timeline: scroll()) {
		.bar:not(.wide) .chips {
			mask-image: linear-gradient(90deg, transparent, #000 var(--fade-l), #000 calc(100% - var(--fade-r)), transparent);
			animation: edges linear both;
			animation-timeline: scroll(self inline);
		}
	}
	@keyframes edges {
		0% { --fade-l: 0px; --fade-r: 28px; }
		15% { --fade-l: 28px; }
		85% { --fade-r: 28px; }
		100% { --fade-l: 28px; --fade-r: 0px; }
	}
	.chip { flex: none; display: inline-flex; align-items: center; gap: 7px; min-height: 36px; padding: 0 13px; border-radius: var(--r-md); background: var(--chip); color: var(--dim-1); font-size: 14px; font-weight: 650; transition: background-color var(--t-fast) var(--ease-out), color var(--t-fast) var(--ease-out); }
	.bar:not(.wide) .chip { position: relative; min-height: 34px; min-width: 40px; padding: 0 11px; justify-content: center; }
	.bar:not(.wide) .chip::after { content: ''; position: absolute; inset: -5px 0; }
	@media (hover: hover) { .chip:hover { background: var(--chip-hover); } }
	.chip[aria-pressed='true'] { background: var(--accent-container); color: var(--accent-text); }
	.n { font-size: 12px; opacity: 0.8; }
</style>
