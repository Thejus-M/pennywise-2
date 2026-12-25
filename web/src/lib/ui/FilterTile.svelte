<script lang="ts">
	// One big tile in a filter strip: an icon circle (the `icon` snippet), an
	// optional count badge and the name under it. Accent tint when picked.
	import type { Snippet } from 'svelte';
	import { press } from '#lib/motion.ts';
	let {
		label,
		active = false,
		count = null,
		small = false,
		title = '',
		onclick,
		oncontextmenu,
		icon
	}: {
		label: string;
		active?: boolean;
		count?: number | null;
		small?: boolean;
		title?: string;
		onclick?: (e: MouseEvent) => void;
		oncontextmenu?: (e: MouseEvent) => void;
		icon: Snippet;
	} = $props();

	// A picked tile scrolls into view inside its strip (not the page).
	let el = $state<HTMLButtonElement>();
	$effect(() => {
		if (!active || !el) return;
		const strip = el.parentElement;
		if (!strip || strip.scrollWidth <= strip.clientWidth) return;
		const l = el.offsetLeft - strip.offsetLeft;
		const r = l + el.offsetWidth;
		if (l < strip.scrollLeft) strip.scrollLeft = Math.max(0, l - 16);
		else if (r > strip.scrollLeft + strip.clientWidth) strip.scrollLeft = r - strip.clientWidth + 32;
	});
</script>

<button type="button" bind:this={el} class="tile" class:small class:on={active} aria-pressed={active} title={title || label} {onclick} {oncontextmenu} use:press>
	<span class="ic">
		{@render icon()}
		{#if count != null}<span class="n">{count}</span>{/if}
	</span>
	<span class="name">{label}</span>
</button>

<style>
	.tile {
		display: grid;
		justify-items: center;
		align-content: start;
		gap: 4px;
		width: 66px;
		padding: 8px 2px 6px;
		border-radius: var(--r-md);
		color: var(--dim-1);
		transition: background-color var(--t-fast) var(--ease-out);
	}
	.tile.small {
		width: 58px;
		padding: 6px 2px 5px;
	}
	@media (hover: hover) { .tile:hover {
		background: var(--fill-hover);
	} }
	.tile.on {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.tile.on .ic :global(> :first-child) {
		box-shadow: 0 0 0 2px var(--accent);
	}
	.ic {
		position: relative;
		display: grid;
		place-items: center;
	}
	.ic :global(> :first-child) {
		border-radius: 50%;
	}
	.n {
		position: absolute;
		top: -5px;
		left: calc(100% - 10px);
		min-width: 16px;
		height: 16px;
		padding: 0 4px;
		box-sizing: border-box;
		border-radius: var(--r-sm);
		background: var(--raised);
		color: var(--fg);
		font-family: var(--mono);
		font-size: 10px;
		font-weight: 700;
		line-height: 16px;
		text-align: center;
		box-shadow: 0 0 0 2px var(--surface);
	}
	.tile.on .n {
		background: var(--accent);
		color: var(--on-accent, #1d1305);
	}
	.name {
		width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
		text-align: center;
		font-size: 11px;
		font-weight: 600;
	}
	.tile.on .name {
		font-weight: 700;
	}
	@media (pointer: coarse) {
		.tile {
			min-height: 64px;
		}
	}
</style>
