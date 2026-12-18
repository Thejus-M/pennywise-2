<script lang="ts">
	// A tall curly brace "}" for a club of bill items: it spans the rows of the
	// club at their right edge; its point carries the club's chip. It draws
	// itself once (stroke), and keeps its shape for any height.
	import { drawPath } from '#lib/motion.ts';
	let { height, color = 'currentColor' }: { height: number; color?: string } = $props();
	const h = $derived(Math.max(36, Math.round(height)));
	const mid = $derived(h / 2);
	const d = $derived(
		`M0 1 C6 1 7 3 7 9 L7 ${mid - 9} C7 ${mid - 3} 9 ${mid} 15 ${mid} C9 ${mid} 7 ${mid + 3} 7 ${mid + 9} L7 ${h - 9} C7 ${h - 3} 6 ${h - 1} 0 ${h - 1}`
	);
</script>

<svg class="brace" width="16" height={h} viewBox="0 0 16 {h}" aria-hidden="true" style="color: {color}">
	<path {d} use:drawPath={{ key: String(h), duration: 520 }} />
</svg>

<style>
	.brace {
		display: block;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
		overflow: visible;
	}
</style>
