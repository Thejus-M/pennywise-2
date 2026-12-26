<script lang="ts">
	// Phone header: brand (or back) and the theme button. The bottom tab bar holds
	// the pages; Settings is under More.
	import { store } from '#lib/store.svelte.ts';
	import ThemeButton from '#lib/ui/ThemeButton.svelte';

	let { back = false }: { back?: boolean } = $props();

</script>

<header>
	{#if back}
		<a class="icon back" href="/" aria-label="Back to home">
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg>
		</a>
	{/if}
	<a class="brand hit" href="/">
		<img src="/icon.svg" alt="" width="26" height="26" />
		<span>pennywise</span>
	</a>
	<span class="spacer"></span>
	{#if store.offline && !store.snap}<span class="off" title="Showing saved data">offline</span>{/if}
	<ThemeButton />
</header>

<style>
	header {
		display: flex;
		align-items: center;
		gap: 2px;
		min-height: 48px;
	}
	@media (max-width: 340px) {
		.brand span {
			display: none;
		}
	}
	.brand {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		font-size: 18px;
		font-weight: 700;
		text-decoration: none;
		margin-right: 8px;
	}
	.spacer {
		flex: 1;
	}
	.off {
		font-size: 13px;
		font-weight: 600;
		color: var(--pending);
		margin-right: 6px;
	}
	.icon {
		position: relative;
		width: 44px;
		height: 44px;
		border-radius: var(--r-lg);
		display: grid;
		place-items: center;
		color: var(--dim-1);
	}
	@media (hover: hover) { .icon:hover {
		background: var(--fill-hover);
	} }
	svg {
		width: 22px;
		height: 22px;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
</style>
