<script lang="ts">
	// A sideways strip of tiles that scrolls to the right, with soft fades on
	// the edges that still hide tiles. The mouse wheel scrolls it sideways.
	// `wrap`: every tile at once, wrapped onto as many lines as needed.
	import type { Snippet } from 'svelte';
	let { wrap = false, label = '', children }: { wrap?: boolean; label?: string; children: Snippet } = $props();

	let el = $state<HTMLDivElement>();
	let atStart = $state(true);
	let atEnd = $state(true);
	function measure() {
		if (!el) return;
		atStart = el.scrollLeft <= 1;
		atEnd = el.scrollLeft + el.clientWidth >= el.scrollWidth - 1;
	}
	$effect(() => {
		if (!el) return;
		wrap;
		el.scrollLeft = 0;
		measure();
		const ro = new ResizeObserver(measure);
		ro.observe(el);
		for (const c of el.children) ro.observe(c);
		return () => ro.disconnect();
	});
	function wheel(e: WheelEvent) {
		if (wrap || !el || el.scrollWidth <= el.clientWidth) return;
		if (Math.abs(e.deltaX) > Math.abs(e.deltaY)) return; // a touchpad already scrolls sideways
		const max = el.scrollWidth - el.clientWidth;
		const next = Math.max(0, Math.min(max, el.scrollLeft + e.deltaY));
		if (next === el.scrollLeft) return;
		e.preventDefault();
		el.scrollLeft = next;
	}
</script>

<div
	class="strip"
	class:wrap
	class:fade-l={!wrap && !atStart}
	class:fade-r={!wrap && !atEnd}
	bind:this={el}
	onscroll={measure}
	onwheel={wheel}
	role="group"
	aria-label={label || undefined}
>
	{@render children()}
</div>

<style>
	.strip {
		display: flex;
		gap: 2px;
		overflow-x: auto;
		overscroll-behavior-x: contain;
		scroll-behavior: smooth;
		scrollbar-width: none;
		padding: 2px;
		margin: -2px;
		--fl: 0px;
		--fr: 0px;
		mask-image: linear-gradient(to right, transparent, #000 var(--fl), #000 calc(100% - var(--fr)), transparent);
	}
	.strip::-webkit-scrollbar {
		display: none;
	}
	.strip.fade-l {
		--fl: 22px;
	}
	.strip.fade-r {
		--fr: 32px;
	}
	.strip.wrap {
		flex-wrap: wrap;
		overflow: visible;
		mask-image: none;
	}
	.strip > :global(*) {
		flex: none;
	}
	@media (prefers-reduced-motion: reduce) {
		.strip {
			scroll-behavior: auto;
		}
	}
</style>
