<script lang="ts">
	// The fetch button's glyph. Anticipation and the spin come from the
	// button's own .spin rules; when a fetch ends, the arrow morphs into a
	// tick (it worked) or a cross (it failed, and the button shakes), then
	// back to the arrow.
	import { store } from '#lib/store.svelte.ts';
	import { replay } from '#lib/motion.ts';

	let el = $state<SVGSVGElement>();
	$effect(() => {
		if (store.fetchOutcome?.ok === false) replay(el?.closest('button'), 'shake');
	});
	const d = $derived(
		store.fetchOutcome?.ok === true ? 'M5 12.5l4.5 4.5L19 7.5' : store.fetchOutcome?.ok === false ? 'M7 7l10 10M17 7 7 17' : 'M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5'
	);
</script>

<svg bind:this={el} viewBox="0 0 24 24" aria-hidden="true" class:done={!!store.fetchOutcome}>
	{#key d}<path {d} class="glyph" />{/key}
</svg>

<style>
	@keyframes morph-in {
		0% {
			opacity: 0;
			transform: scale(0.4) rotate(-45deg);
		}
		60% {
			opacity: 1;
			transform: scale(1.15);
		}
	}
	svg {
		width: 22px;
		height: 22px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.glyph {
		transform-box: fill-box;
		transform-origin: center;
		animation: morph-in 320ms var(--ease-settle) both;
	}
	.done .glyph {
		stroke-width: 2.4;
	}
</style>
