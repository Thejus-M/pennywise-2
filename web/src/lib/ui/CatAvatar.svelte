<script lang="ts">
	// Cashew-style category circle: a tint of the category colour with the
	// glyph in the full colour. No category: a neutral circle with an arrow.
	import { store, M } from '#lib/store.svelte.ts';
	import CatIcon from './CatIcon.svelte';

	let {
		category = '',
		sub = '',
		amount = 0,
		transfer = false,
		size = 40,
		badge = true,
		parts = undefined
	}: { category?: string; sub?: string; amount?: number; transfer?: boolean; size?: number; badge?: boolean; /** One payment in several categories, largest first: two halves and their number. */ parts?: { category: string; subcategory: string; amount: number }[] } = $props();

	const cat = $derived(category ? store.categories.find((c: any) => c.name === category) : null);
	const color = $derived(transfer ? 'var(--accent)' : cat?.color || (amount < 0 ? 'var(--debit)' : 'var(--credit)'));
	// Miscellaneous and unknown have their own glyphs (a grid, a question mark), not a dot or an arrow.
	const named = $derived(category.toLowerCase());
	const icon = $derived(
		transfer
			? 'arrow-left-right'
			: /^(unknown|uncategori[sz]ed)/.test(named)
				? 'circle-question-mark'
				: /^(misc|other)/.test(named)
					? 'layout-grid'
					: cat
						? M.categoryIcon(category, store.categories)
						: 'circle-question-mark'
	);
	const many = $derived((parts?.length ?? 0) > 1 && !transfer);
	const halves = $derived(
		(many ? parts!.slice(0, 2) : []).map((p) => ({
			color: store.categories.find((c: any) => c.name === p.category)?.color || 'var(--dim-2)',
			glyph: (p.subcategory && M.subcategoryIcon(p.category, p.subcategory, store.categories)) || (p.category ? M.categoryIcon(p.category, store.categories) : '') || 'circle-question-mark'
		}))
	);
	const subIcon = $derived(cat && sub ? M.subcategoryIcon(category, sub, store.categories) : '');
</script>

{#if many}
	<span class="av many" style="--s: {size}px; --a: {halves[0].color}; --b: {halves[1].color}" title={parts!.map((p) => `${p.category || 'No category'}${p.subcategory ? ' › ' + p.subcategory : ''}: ₹${M.formatGrouped(p.amount)}`).join('\n')} aria-hidden="true">
		<span class="ico one"><CatIcon glyph={halves[0].glyph} size={Math.round(size * 0.36)} /></span>
		<span class="ico two"><CatIcon glyph={halves[1].glyph} size={Math.round(size * 0.36)} /></span>
		{#if badge}<span class="badge n">{parts!.length}</span>{/if}
	</span>
{:else}
<span
	class="av"
	class:plain={!cat && !transfer}
	style="--c: {color}; --s: {size}px"
	title={category ? `${category}${sub ? ' › ' + sub : ''}` : ''}
	aria-hidden="true"
>
	<span class="ico"><CatIcon glyph={subIcon || icon} size={Math.round(size * 0.5)} /></span>
	{#if subIcon && badge && size >= 22}
		<!-- The category itself, as a small circle at the bottom right. -->
		<span class="badge ico"><CatIcon glyph={icon} size={Math.max(8, Math.round(size * 0.3))} /></span>
	{/if}
</span>
{/if}

<style>
	.av.many { background: linear-gradient(135deg, color-mix(in srgb, var(--a) 26%, var(--surface)) calc(50% - 0.5px), color-mix(in srgb, var(--fg) 34%, var(--surface)) calc(50% - 0.5px) calc(50% + 0.5px), color-mix(in srgb, var(--b) 26%, var(--surface)) calc(50% + 0.5px)); }
	.one, .two { position: absolute; }
	.one { left: 15%; top: 13%; color: color-mix(in srgb, var(--a) 80%, var(--fg)); }
	.two { right: 13%; bottom: 13%; color: color-mix(in srgb, var(--b) 80%, var(--fg)); }
	.av {
		position: relative;
		flex: none;
		width: var(--s);
		height: var(--s);
		border-radius: 50%;
		display: grid;
		place-items: center;
		background: color-mix(in srgb, var(--c) 24%, var(--surface));
		color: color-mix(in srgb, var(--c) 80%, var(--fg));
		font-size: calc(var(--s) * 0.45);
		line-height: 1;
	}
	.av.plain {
		background: var(--chip);
		color: var(--c);
	}
	.av.many .badge.n { background: var(--fg); color: var(--surface); right: -6px; bottom: -5px; width: calc(var(--s) * 0.42); height: calc(var(--s) * 0.42); font-size: calc(var(--s) * 0.28); font-weight: 800; }
	.badge {
		position: absolute;
		right: -2px;
		bottom: -2px;
		width: calc(var(--s) * 0.46);
		height: calc(var(--s) * 0.46);
		border-radius: 50%;
		display: grid;
		place-items: center;
		background: color-mix(in srgb, var(--c) 70%, var(--surface));
		color: var(--surface);
		font-size: calc(var(--s) * 0.24);
		box-shadow: 0 0 0 calc(var(--s) / 22 + 0.6px) var(--surface);
	}
</style>
