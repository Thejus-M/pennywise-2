<script lang="ts">
	// A checkmark that draws itself once (stroke), for done states.
	import { drawPath } from '#lib/motion.ts';
	let { size = 14 }: { size?: number } = $props();
</script>

<svg class="chk" viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
	<path use:drawPath={{ duration: 420 }} d="M5 12.5l4.5 4.5L19 7.5" />
</svg>

<style>
	.chk {
		display: inline-block;
		vertical-align: -2px;
		fill: none;
		stroke: currentColor;
		stroke-width: 3;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
</style>
