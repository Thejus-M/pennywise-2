<script lang="ts">
	// A category glyph as a line icon in the current text colour, so it follows
	// the theme in every browser. A glyph with no drawing (a user's own emoji)
	// is shown as text.
	import { glyphIcon } from '#lib/p2/icons.ts';
	import { iconNodes } from '#lib/p2/catIcons.ts';
	let { glyph = '', size = 18 }: { glyph?: string; size?: number } = $props();
	const P: Record<string, string> = {
		bag: 'M6 8h12l-1 12H7L6 8zM9 8V6a3 3 0 0 1 6 0v2',
		cart: 'M3 4h2l2.5 11h10L20 8H6.5M10 20h.01M17 20h.01',
		food: 'M7 3v8M5 3v5a2 2 0 0 0 4 0V3M7 11v10M16 21V3c-2 1.5-3 4-3 7h3',
		bus: 'M6 4h12v12H6zM6 11h12M8 19v-3M16 19v-3M9 14h.01M15 14h.01',
		car: 'M5 16V12l2-5h10l2 5v4M4 16h16M7 19v-3M17 19v-3M8 12h.01M16 12h.01',
		pill: 'M10.5 20.5a5 5 0 0 1-7-7l6-6a5 5 0 0 1 7 7zM8.5 8.5l7 7',
		shield: 'M12 3l7 3v6c0 4.5-3 7.5-7 9-4-1.5-7-4.5-7-9V6l7-3z',
		bottle: 'M10 3h4v4l2 3v11H8V10l2-3V3zM8 13h8',
		gym: 'M4 9v6M7 7v10M17 7v10M20 9v6M7 12h10',
		repeat: 'M4 11V9a3 3 0 0 1 3-3h12l-3-3M20 13v2a3 3 0 0 1-3 3H5l3 3',
		film: 'M4 5h16v14H4zM8 5v14M16 5v14M4 9h4M4 15h4M16 9h4M16 15h4',
		plane: 'M3 14l18-7-6 13-3-5-9-1zM12 15l3-3',
		cap: 'M2 9l10-5 10 5-10 5-10-5zM6 11v5c3 2 9 2 12 0v-5M22 9v5',
		family: 'M8 7a2 2 0 1 0 0-.01M16 7a2 2 0 1 0 0-.01M4 20v-5a4 4 0 0 1 8 0v5M12 20v-5a4 4 0 0 1 8 0v5',
		bank: 'M3 9l9-5 9 5M5 10v8M10 10v8M14 10v8M19 10v8M3 20h18',
		calc: 'M6 3h12v18H6zM9 7h6M9 12h.01M12 12h.01M15 12h.01M9 16h.01M12 16h.01M15 16h.01',
		house: 'M3 11l9-7 9 7M5 10v10h14V10M10 20v-6h4v6',
		bulb: 'M9 18h6M10 21h4M12 3a6 6 0 0 0-4 10.5c.7.7 1 1.5 1 2.5h6c0-1 .3-1.8 1-2.5A6 6 0 0 0 12 3z',
		work: 'M4 8h16v11H4zM9 8V5h6v3M4 13h16',
		store: 'M4 9l1.5-5h13L20 9M4 9v11h16V9M4 9h16M10 20v-5h4v5',
		chart: 'M4 20V4M4 20h16M8 16v-4M12 16V8M16 16v-6',
		gift: 'M4 10h16v10H4zM3 7h18v3H3zM12 7v13M12 7c-2-4-6-3-4 0M12 7c2-4 6-3 4 0',
		plus: 'M12 5v14M5 12h14',
		back: 'M9 14L4 9l5-5M4 9h11a5 5 0 0 1 0 10h-3',
		receipt: 'M6 3h12v18l-3-2-3 2-3-2-3 2V3zM9 8h6M9 12h6',
		swap: 'M7 4L3 8l4 4M3 8h14M17 12l4 4-4 4M21 16H7',
		down: 'M12 5v14M6 13l6 6 6-6',
		up: 'M12 19V5M6 11l6-6 6 6',
		coffee: 'M4 9h13v5a5 5 0 0 1-5 5H9a5 5 0 0 1-5-5V9zM17 10h1a3 3 0 0 1 0 6h-1M8 3v3M12 3v3',
		moon: 'M20 14A8 8 0 1 1 10 4a6 6 0 0 0 10 10z',
		phone: 'M7 3h10v18H7zM11 18h2',
		wifi: 'M2 9a15 15 0 0 1 20 0M5 12.5a10 10 0 0 1 14 0M8.5 16a5 5 0 0 1 7 0M12 19.5h.01',
		bolt: 'M13 3L5 14h6l-1 7 8-11h-6l1-7z',
		heart: 'M12 20s-8-5-8-11a4 4 0 0 1 8-1 4 4 0 0 1 8 1c0 6-8 11-8 11z',
		book: 'M4 4h6a2 2 0 0 1 2 2v14a2 2 0 0 0-2-2H4zM20 4h-6a2 2 0 0 0-2 2v14a2 2 0 0 1 2-2h6z',
		bike: 'M6 17a3 3 0 1 0 0-.01M18 17a3 3 0 1 0 0-.01M6 17l4-8h5l3 8M9 6h3M12 17l-2-8',
		people: 'M9 8a3 3 0 1 0 0-.01M3 20a6 6 0 0 1 12 0M16 5a3 3 0 0 1 0 6M17 14a5 5 0 0 1 4 6',
		pm: 'M12 4v8M8 8h8M8 19h8',
		grid: 'M4 4h6v6H4zM14 4h6v6h-6zM4 14h6v6H4zM14 14h6v6h-6z',
		help: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18zM9.7 9.5a2.4 2.4 0 1 1 3.4 2.2c-.7.4-1.1.9-1.1 1.7M12 17h.01',
		dot: 'M12 12h.01'
	};
	const nodes = $derived(iconNodes(glyph));
	const name = $derived(glyphIcon(glyph));
</script>

{#if nodes}
	<svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
		{#each nodes as [tag, attrs]}<svelte:element this={tag} {...attrs} />{/each}
	</svg>
{:else if name && P[name]}
	<svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true"><path d={P[name]} /></svg>
{:else}
	<span class="txt">{glyph}</span>
{/if}

<style>
	svg {
		flex: none;
		display: block;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.9;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.txt {
		line-height: 1;
	}
</style>
