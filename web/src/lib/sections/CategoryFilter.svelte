<script lang="ts">
	// Category and subcategory filter, shared by the wide filters pane and the
	// phone filter sheet. One sideways strip of big icon tiles (All, each
	// category with its count, Uncategorized); "Show all" wraps every tile onto
	// as many lines as needed. A picked category shows its subcategories in a
	// second strip under it. Counts follow the other filter parts, so a count is
	// the number of rows the pick will show.
	import { store } from '#lib/store.svelte.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import TileStrip from '#lib/ui/TileStrip.svelte';
	import FilterTile from '#lib/ui/FilterTile.svelte';
	import { categoryCounts, NO_CATEGORY, UNCATEGORIZED, UNCATEGORIZED_LABEL } from '#lib/categories.ts';
	import { slide } from 'svelte/transition';
	import { quintOut } from '#lib/motion.ts';

	// `compact` is accepted for older callers; the strip is compact on every screen.
	let { showAll = $bindable(false) }: { compact?: boolean; showAll?: boolean } = $props();

	// The two "nothing chosen" tiles are always listed (with 0 when no row is in them), first.
	const base = $derived(categoryCounts(store.beforeCategory, store.category, store.subcategory));
	const cats = $derived([
		...[NO_CATEGORY, UNCATEGORIZED].map((n) => base.find((c) => c.name === n) ?? { name: n, n: 0, subs: [] as [string, number][] }),
		...base.filter((c) => c.name !== NO_CATEGORY && c.name !== UNCATEGORIZED)
	]);
	const picked = $derived(cats.find((c) => c.name === store.category) ?? null);
	const subs = $derived(
		picked && (picked.subs.length > 1 || (picked.subs.length === 1 && picked.subs[0][0] !== '(none)')) ? picked.subs : []
	);
</script>

<div class="cf">
	<TileStrip wrap={showAll} label="Category">
		<FilterTile label="All" active={!store.category} onclick={() => store.pickCategory('')}>
			{#snippet icon()}
				<span class="all"><svg viewBox="0 0 24 24" aria-hidden="true"><rect x="4" y="4" width="7" height="7" rx="2" /><rect x="13" y="4" width="7" height="7" rx="2" /><rect x="4" y="13" width="7" height="7" rx="2" /><rect x="13" y="13" width="7" height="7" rx="2" /></svg></span>
			{/snippet}
		</FilterTile>
		{#each cats as c (c.name)}
			{@const on = store.category === c.name}
			{@const none = c.name === UNCATEGORIZED || c.name === NO_CATEGORY}
			{@const nm = c.name === UNCATEGORIZED ? UNCATEGORIZED_LABEL : c.name}
			<FilterTile
				label={nm}
				title={`${nm} · ${c.n}`}
				count={c.n}
				active={on}
				onclick={() => store.pickCategory(on ? '' : c.name)}
				oncontextmenu={(e) => {
					e.preventDefault();
					if (on) store.pickCategory('');
				}}
			>
				{#snippet icon()}
					{#if none}<span class="none">?</span>{:else}<CatAvatar category={c.name} amount={-1} size={34} badge={false} />{/if}
				{/snippet}
			</FilterTile>
		{/each}
	</TileStrip>

	{#if subs.length}
		<div class="subs" transition:slide={{ duration: 220, easing: quintOut }}>
			<TileStrip label="{store.category} subcategories">
				<FilterTile small label="All" active={!store.subcategory} onclick={() => store.pickCategory(store.category)}>
					{#snippet icon()}<CatAvatar category={store.category} amount={-1} size={26} badge={false} />{/snippet}
				</FilterTile>
				{#each subs as [s, n] (s)}
					{@const son = store.subcategory === s}
					<FilterTile
						small
						label={s === '(none)' ? 'No sub' : s}
						title={s === '(none)' ? `No subcategory · ${n}` : `${s} · ${n}`}
						count={n}
						active={son}
						onclick={() => store.pickCategory(store.category, son ? '' : s)}
					>
						{#snippet icon()}
							{#if s === '(none)'}<span class="none small">–</span>{:else}<CatAvatar category={store.category} sub={s} amount={-1} size={26} badge={false} />{/if}
						{/snippet}
					</FilterTile>
				{/each}
			</TileStrip>
		</div>
	{/if}
</div>

<style>
	.cf {
		display: grid;
		gap: 6px;
		min-width: 0;
	}
	.subs {
		min-width: 0;
		padding-left: 8px;
		border-left: 2px solid color-mix(in srgb, var(--accent) 50%, transparent);
	}
	.all,
	.none {
		width: 34px;
		height: 34px;
		display: grid;
		place-items: center;
		background: var(--chip);
		color: var(--dim-1);
		font-weight: 700;
	}
	.none.small {
		width: 26px;
		height: 26px;
	}
	.all svg {
		width: 16px;
		height: 16px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
	}
</style>
