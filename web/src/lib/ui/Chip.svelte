<script lang="ts">
	// The widget's FilterChip: tonal, borderless, full pill; accent tint when active.
	import type { Snippet } from 'svelte';
	import { press } from '#lib/motion.ts';
	let {
		active = false,
		dim = false,
		title = '',
		onclick,
		oncontextmenu,
		children
	}: {
		active?: boolean;
		dim?: boolean;
		title?: string;
		onclick?: (e: MouseEvent) => void;
		oncontextmenu?: (e: MouseEvent) => void;
		children: Snippet;
	} = $props();
</script>

<button type="button" class="chip hit" class:active class:dim {title} aria-pressed={active} {onclick} {oncontextmenu} use:press>
	{@render children()}
</button>

<style>
	.chip {
		display: inline-flex;
		align-items: center;
		gap: calc(4 * var(--dp));
		height: calc(26 * var(--dp));
		padding: 0 calc(9 * var(--dp));
		border-radius: var(--r-pill);
		background: var(--chip);
		font-size: var(--fs-caption);
		white-space: nowrap;
		transition: background-color 100ms var(--ease), color 100ms var(--ease);
	}
	@media (hover: hover) { .chip:hover {
		background: var(--chip-hover);
	} }
	.chip.active {
		background: var(--chip-active);
		color: var(--accent-text);
		font-weight: 700;
	}
	@media (hover: hover) { .chip.active:hover {
		background: var(--chip-active-hover);
	} }
	.chip.dim {
		opacity: 0.55;
	}
	@media (pointer: coarse) {
		.chip {
			min-height: 36px;
		}
	}
</style>
