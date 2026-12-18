<script lang="ts">
	// The few UI icons, drawn in the same stroke as the rail icons.
	let { name, size = 18 }: { name: 'left' | 'right' | 'down' | 'up' | 'close' | 'check' | 'pencil' | 'equals' | 'percent' | 'layers' | 'rupee' | 'undo' | 'checkcircle' | 'eye' | 'eyeoff'; size?: number } = $props();
	const paths = {
		left: 'M15 5l-7 7 7 7',
		right: 'M9 5l7 7-7 7',
		down: 'M5 9l7 7 7-7',
		up: 'M5 15l7-7 7 7',
		close: 'M6 6l12 12M18 6 6 18',
		check: 'M5 12.5l4.5 4.5L19 7.5',
		pencil: 'M4 20h4L18.5 9.5a2.1 2.1 0 0 0-3-3L5 17v3zM13.5 7.5l3 3',
		equals: 'M5 9h14M5 15h14',
		percent: 'M19 5 5 19M7.5 6.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3zM16.5 14.5a1.5 1.5 0 1 1 0 3 1.5 1.5 0 0 1 0-3z',
		layers: 'M12 4 3 9l9 5 9-5-9-5zM3 14l9 5 9-5',
		rupee: 'M7 5h10M7 9h10M7 5c5 0 7 2 7 4s-2 4-7 4l7 6',
		undo: 'M9 6 4 11l5 5M4 11h9a5 5 0 0 1 0 10h-3',
		eye: 'M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z',
		eyeoff: 'M3 3l18 18M10.6 6.2A9.8 9.8 0 0 1 12 6c6.4 0 10 6 10 6a17 17 0 0 1-3.2 3.9M6.4 7.6A16 16 0 0 0 2 12s3.6 6 10 6c1.6 0 3-.3 4.3-.9M9.9 10a3 3 0 0 0 4.1 4.1',
		checkcircle: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM8 12.5l3 3 5-6'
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
