<script lang="ts">
	// The few UI icons, drawn in the same stroke as the rail icons.
	let { name, size = 18 }: { name: 'left' | 'right' | 'down' | 'up' | 'close' | 'check' | 'pencil'; size?: number } = $props();
	const paths = {
		left: 'M15 5l-7 7 7 7',
		right: 'M9 5l7 7-7 7',
		down: 'M5 9l7 7 7-7',
		up: 'M5 15l7-7 7 7',
		close: 'M6 6l12 12M18 6 6 18',
		check: 'M5 12.5l4.5 4.5L19 7.5',
		pencil: 'M4 20h4L18.5 9.5a2.1 2.1 0 0 0-3-3L5 17v3zM13.5 7.5l3 3'
	};
</script>

<svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true"><path d={paths[name]} /></svg>

<style>
	svg {
		flex: none;
		display: block;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
</style>
