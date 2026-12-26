<script lang="ts">
	// UPI's two leaning triangles, orange and green, in a 1×1 box like the bank marks.
	let { size = 16 }: { size?: number } = $props();
</script>

<svg viewBox="0 0 1 1" style="width: calc({size} * var(--dp)); height: calc({size} * var(--dp))" aria-hidden="true">
	<polygon points="0.46,0.02 0.94,0.5 0.22,0.98" fill="#0E8635" />
	<polygon points="0.3,0.02 0.78,0.5 0.06,0.98" fill="#E9661C" />
</svg>
