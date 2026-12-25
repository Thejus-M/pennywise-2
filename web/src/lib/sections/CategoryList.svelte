<script lang="ts">
	// The category group as a searchable list: "No category" and "Other
	// categories" first, then each category with its count. A picked category
	// opens its subcategories under it. Counts follow the other filters, so a
	// count is the number of rows the pick shows. One list for the toolbar
	// popover (laptop) and the filter sheet (phone).
	import { store } from '#lib/store.svelte.ts';
	import FilterTile from '#lib/ui/FilterTile.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import { categoryCounts, NO_CATEGORY, UNCATEGORIZED, UNCATEGORIZED_LABEL } from '#lib/categories.ts';

	// The list stays open so several items can be picked.
	let q = $state('');

	type Cat = { name: string; n: number; subs: [string, number][] };
	const base = $derived(categoryCounts(store.beforeCategory, store.picks));
	const pins = [NO_CATEGORY, UNCATEGORIZED];
	const all = $derived<Cat[]>([
		...pins.map((n) => base.find((c) => c.name === n) ?? { name: n, n: 0, subs: [] }),
		...base.filter((c) => !pins.includes(c.name))
	]);
	const label = (name: string) => (name === UNCATEGORIZED ? UNCATEGORIZED_LABEL : name);
	const term = $derived(q.trim().toLowerCase());
	const shown = $derived(
		term
			? all.filter((c) => label(c.name).toLowerCase().includes(term) || c.subs.some(([s]) => s.toLowerCase().includes(term)))
			: all.filter((c) => c.n > 0 || touched(c.name))
	);
	const isPin = (name: string) => pins.includes(name);
	/** The subcategories worth listing: more than "no subcategory" alone. */
	const subsOf = (c: Cat) => (c.subs.length > 1 || (c.subs.length === 1 && c.subs[0][0] !== '(none)') ? c.subs : []);
	const has = (c: string, s = '') => store.picks.some((p) => p.c === c && p.s === s);
	const touched = (c: string) => store.picks.some((p) => p.c === c);
	const open = (c: Cat) => touched(c.name) || (!!term && subsOf(c).some(([s]) => s.toLowerCase().includes(term)));
	const subLabel = (s: string) => (s === '(none)' ? 'No subcategory' : s);

	const pick = (c: Cat) => store.togglePick(c.name);
	const pickSub = (c: Cat, s: string) => store.togglePick(c.name, s);
</script>

<div class="cl">
	<label class="find">
		<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4.5 4.5" /></svg>
		<input type="search" placeholder="Find a category" bind:value={q} aria-label="Find a category" />
	</label>
	{#if store.picks.length}
		<div class="sel">
			<span>{store.picks.length} selected</span>
			<button type="button" onclick={() => (store.picks = [])}>Clear</button>
		</div>
	{/if}
	<!-- Circles, as in the category picker. The subcategories of a picked one open in a row under its line. -->
	<div class="grid" role="group" aria-label="Categories">
		{#each shown as c (c.name)}
			<div class="cell" class:part={touched(c.name) && !has(c.name)}>
				<FilterTile label={label(c.name)} count={c.n} active={has(c.name)} onclick={() => pick(c)}>
					{#snippet icon()}{#if isPin(c.name)}<span class="q">?</span>{:else}<CatAvatar category={c.name} amount={-1} size={48} badge={false} />{/if}{/snippet}
				</FilterTile>
			</div>
			{#if open(c) && subsOf(c).length}
				<div class="subs" role="group" aria-label="Subcategories of {label(c.name)}">
					{#each subsOf(c) as [s, n] (s)}
						<FilterTile small label={subLabel(s)} count={n} active={has(c.name, s)} onclick={() => pickSub(c, s)}>
							{#snippet icon()}{#if s === '(none)'}<span class="q sm">–</span>{:else}<CatAvatar category={c.name} sub={s} amount={-1} size={38} badge={false} />{/if}{/snippet}
						</FilterTile>
					{/each}
				</div>
			{/if}
		{:else}
			<p class="none">No category matches "{q}"</p>
		{/each}
	</div>
</div>

<style>
	.cl {
		display: grid;
		gap: 8px;
		min-height: 0;
	}
	.find {
		position: relative;
		display: flex;
		align-items: center;
	}
	.find svg {
		position: absolute;
		left: 10px;
		width: 14px;
		height: 14px;
		fill: none;
		stroke: var(--dim-2);
		stroke-width: 2;
		stroke-linecap: round;
		pointer-events: none;
	}
	.find input {
		width: 100%;
		height: 42px;
		padding: 0 12px 0 34px;
		border: 1px solid transparent;
		border-radius: var(--r-md);
		background: var(--chip);
		color: var(--fg);
		font-size: 16px;
		outline: none;
	}
	.find input:focus { border-color: var(--accent); }
	.grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(72px, 1fr)); grid-auto-flow: dense; gap: 8px 4px; justify-items: center; padding-top: 6px; max-height: min(56vh, 460px); overflow-y: auto; overscroll-behavior: contain; }
	.cell.part :global(.ic > :first-child) { box-shadow: 0 0 0 2px var(--accent); }
	.subs { grid-column: 1 / -1; justify-self: stretch; display: flex; flex-wrap: wrap; gap: 4px; padding: 8px 6px; border-radius: var(--r-lg); background: var(--fill-normal); }
	.q { display: grid; place-items: center; width: 48px; height: 48px; background: var(--chip); color: var(--dim-1); font-weight: 700; font-size: 18px; }
	.q.sm { width: 38px; height: 38px; font-size: 15px; }
	.none { grid-column: 1 / -1; padding: 12px 10px; color: var(--dim-2); font-size: 13px; }
	@media (max-width: 899px) { .grid { max-height: none; overflow: visible; } }
	.sel {
		display: flex;
		align-items: center;
		justify-content: space-between;
		font-size: 12px;
		color: var(--dim-2);
	}
	.sel button {
		color: var(--accent);
		font-size: 12px;
	}
</style>
