<!-- The widget's "Original bill": a fold with a small photo; open, the whole
     photo on white; a tap on it opens the bill viewer. The fold is shared
     between payments, like the widget's origBillOpen. -->
<script module lang="ts">
	let shared = $state({ open: false });
</script>

<script lang="ts">
	import { photoUrl } from '../bills.ts';
	import { buzz } from '../haptics.ts';

	let { id, onopen }: { id: string; onopen: () => void } = $props();
</script>

<div class="ob">
	<button class="fold" aria-expanded={shared.open} onclick={() => ((shared.open = !shared.open), buzz('tap'))}>
		<svg class="car" class:open={shared.open} viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg>
		<img class="mini" src={photoUrl(id)} alt="" loading="lazy" />
		<span>Original bill</span>
	</button>
	{#if shared.open}
		<button class="photo" onclick={onopen} aria-label="Open the bill">
			<img src={photoUrl(id)} alt="The bill" loading="lazy" />
		</button>
	{/if}
</div>

<style>
	.ob {
		display: grid;
		gap: 6px;
	}
	.fold {
		all: unset;
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: 32px;
		cursor: pointer;
		color: color-mix(in srgb, var(--fg) 75%, transparent);
		font-size: var(--t-sm);
	}
	.fold:focus-visible,
	.photo:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
		border-radius: 6px;
	}
	.car {
		width: 14px;
		height: 14px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2.4;
		transition: transform var(--t-fast) var(--ease-out);
	}
	.car.open {
		transform: rotate(90deg);
	}
	.mini {
		width: 16px;
		height: 20px;
		object-fit: cover;
		border-radius: 2px;
		background: #fff;
	}
	.photo {
		all: unset;
		display: block;
		cursor: zoom-in;
		border-radius: 8px;
		overflow: hidden;
		background: #fff;
		max-height: 70vh;
	}
	.photo img {
		display: block;
		width: 100%;
		max-height: 70vh;
		object-fit: contain;
	}
</style>
