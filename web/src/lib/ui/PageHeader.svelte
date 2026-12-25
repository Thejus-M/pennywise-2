<script lang="ts">
	// The top of every page: the title in one place and one size, a figure or a count beside it, and
	// the page's buttons at the right. On a phone the back arrow is on the same line.
	import type { Snippet } from 'svelte';
	import { store } from '#lib/store.svelte.ts';
	import Way from './Way.svelte';

	let { title, way = true, back = '/', backLabel = 'Back to Home', lead = '', sub = '', beside, actions }: { title: string; /** The line over the title that says where the page is. */ way?: boolean; back?: string; backLabel?: string; lead?: string; /** A page below another one: a line under the title, and the back arrow on every width. */ sub?: string; beside?: Snippet; actions?: Snippet } = $props();
	// Back goes to the last page of the app when there is one, else to the parent.
	function goBack(e: MouseEvent) {
		if (e.metaKey || e.ctrlKey || e.button || !store.navigated) return;
		e.preventDefault();
		history.back();
	}
</script>

<svelte:head><title>{title} · pennywise</title></svelte:head>

<header>
	{#if way}<Way />{/if}
	{#if back && (!store.wide || sub)}
		<a class="back" href={back} aria-label={store.navigated ? 'Back' : backLabel} onclick={goBack}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg></a>
	{/if}
	{#if sub}<div class="ttl"><h1>{title}</h1><p class="sub">{sub}</p></div>{:else}<h1>{title}</h1>{/if}
	{#if beside}<div class="beside">{@render beside()}</div>{/if}
	{#if actions}<div class="acts">{@render actions()}</div>{/if}
</header>
{#if lead}<p class="lead">{lead}</p>{/if}

<style>
	header {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 12px;
		min-height: 48px;
	}
	h1 {
		margin: 0;
		min-width: 0;
		font-size: 20px;
		font-weight: 700;
		line-height: 1.2;
		overflow-wrap: anywhere;
	}
	@media (min-width: 900px) {
		header { min-height: 40px; gap: 8px 24px; }
		h1 { font-size: var(--t-xl); }
	}
	.back {
		flex: none;
		width: 44px;
		height: 44px;
		margin: 0 -8px 0 -12px;
		display: grid;
		place-items: center;
		border-radius: var(--r-md);
		color: var(--fg);
	}
	.back svg { width: 22px; height: 22px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
	.ttl { flex: 1 1 0; min-width: 0; }
	.ttl h1 { font-size: 20px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.sub { margin: 2px 0 0; color: var(--dim-2); font-size: 13px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.beside { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 24px; color: var(--dim-2); font-size: 14px; }
	.acts { margin-left: auto; display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
	.lead { margin: 0; color: var(--dim-1); font-size: 14px; max-width: 68ch; }
</style>
