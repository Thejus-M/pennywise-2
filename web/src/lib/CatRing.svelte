<!-- A category's ring (DESIGN.md §6): the top category's icon, tinted by its
     colour, with a small badge for the subcategory, as in the first Pennywise. -->
<script lang="ts">
	import { iconOf } from './catIcons.ts';
	import { category, categoryColor } from './ledger.svelte.ts';

	let { id, size = 40, badge = true }: { id: string | null | undefined; size?: number; badge?: boolean } = $props();

	const c = $derived(category(id));
	const top = $derived(c?.parent_id ? category(c.parent_id) : c);
	const color = $derived(categoryColor(id));
	// With a badge, the ring is the top category and the badge the subcategory;
	// without one, the ring is the category's own icon.
	const Top = $derived(badge ? iconOf(top) : iconOf(c, top?.key));
	const Sub = $derived(badge && c?.parent_id ? iconOf(c, top?.key) : null);
</script>

<span class="ring" class:none={!c} style:--c={color ?? 'var(--muted)'} style:--size="{size}px" aria-hidden="true">
	<Top size={Math.round(size * 0.48)} strokeWidth={1.8} />
	{#if badge && Sub}
		<span class="sub"><Sub size={Math.round(size * 0.3)} strokeWidth={2.2} /></span>
	{/if}
</span>

<style>
	.ring {
		position: relative;
		flex: none;
		display: grid;
		place-items: center;
		width: var(--size);
		height: var(--size);
		border-radius: 50%;
		background: color-mix(in oklab, var(--c) 24%, var(--bg));
		box-shadow: inset 0 0 0 2px color-mix(in oklab, var(--c) 60%, transparent);
		color: color-mix(in oklab, var(--c) 55%, var(--fg));
	}
	.ring.none {
		background: var(--surface);
		box-shadow: inset 0 0 0 2px var(--line);
		color: var(--muted);
	}
	.sub {
		position: absolute;
		right: -4px;
		bottom: -4px;
		display: grid;
		place-items: center;
		width: calc(var(--size) * 0.5);
		height: calc(var(--size) * 0.5);
		border-radius: 50%;
		background: color-mix(in oklab, var(--c) 40%, var(--bg));
		box-shadow: 0 0 0 2px var(--bg);
		color: var(--fg);
	}
</style>
