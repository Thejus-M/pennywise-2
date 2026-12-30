<script lang="ts">
	// One quiet line on every page: offline, old data, a new version, the AI at work. The fetches have FetchDock.
	import { store } from '#lib/store.svelte.ts';
	import { ago } from '#lib/insights.ts';
	import { rise } from '#lib/motion.ts';

	let why = $state(false);
	const NAMES: Record<string, string> = { cards: 'Cards', bills: 'Receipts', people: 'People', trips: 'Trips', recurring: 'Recurring payments', goods: 'Items', guesses: 'AI answers' };
	const partNames = $derived(store.failed.map((f) => NAMES[f] ?? f).join(', '));
</script>

{#if store.newVersion && !store.anyFetching && !store.offline}
	<div class="line room" role="status" aria-live="polite" transition:rise={{ y: 10, scale: 0.96, duration: 260 }}>
		<span>A new version is ready.</span>
		<button class="why" onclick={() => location.reload()}>Reload</button>
	</div>
{:else if !store.anyFetching && (store.snap || store.offline || store.refreshError) && (store.partial || store.offline || store.refreshError || store.failed.length || (store.refreshing && store.now - Date.parse(store.cachedAt || '') > 60_000))}
	<div class="line" class:room={store.offline || !!store.refreshError || store.failed.length > 0} role="status" aria-live="polite" transition:rise={{ y: 10, scale: 0.96, duration: 260 }}>
		<span class="pulse" class:still={store.offline}></span>
		{#if store.offline}
			<span>Offline{#if store.snap}&nbsp;· saved {ago(store.cachedAt, store.now)}{/if}</span>
			<button class="why" aria-expanded={why} onclick={() => (why = !why)}>Why?</button>
			{#if why}<span class="full">Pennywise does not answer at {location.host}. {store.snap ? 'You see the saved data. ' : ''}Changes and photos do not work until it is back.</span>{/if}
		{:else if store.refreshError}
			<span title={store.refreshError}>Your payments did not {store.snap ? 'refresh' : 'load'}.</span>
			<button class="why" onclick={() => store.refresh()}>Try again</button>
		{:else if store.failed.length}
			<span>{partNames} did not load.</span>
			<button class="why" onclick={() => store.refresh()}>Try again</button>
		{:else if store.partial}
			Showing the last 60 days · loading the rest…
		{:else}
			Showing saved data from {ago(store.cachedAt, store.now)} · updating…
		{/if}
	</div>
{:else if store.aiRun && !store.anyFetching}
	<div class="line ai" role="status" aria-live="polite" transition:rise={{ y: 10, scale: 0.96, duration: 260 }}>
		<span class="pulse"></span>
		<span class="aiw">AI is looking at your payments{store.aiRun.total ? ` · ${store.aiRun.done} of ${store.aiRun.total}` : '…'}
			{#if store.aiRun.says}<small>{store.aiRun.says.replace(/\s+/g, ' ').slice(-46)}</small>{/if}</span>
	</div>
{/if}

<style>
	/* A floating pill: it takes no room in the page, so it cannot push the
	   content down and back (QA R1-11). Taps go through it. */
	.line {
		position: fixed;
		top: calc(6px + env(safe-area-inset-top));
		/* In the middle with no transform: the entry motion needs that for itself. */
		left: 0;
		right: 0;
		max-width: calc(100vw - 24px);
		box-sizing: border-box;
		z-index: 30;
		pointer-events: none;
		box-shadow: 0 2px 10px rgb(0 0 0 / 0.25);
		display: flex;
		align-items: center;
		gap: 8px;
		width: fit-content;
		margin: 0 auto;
		padding: 4px 12px;
		border-radius: var(--r-pill);
		background: var(--raised);
		color: var(--dim-2);
		font-size: 12px;
		font-weight: 600;
	}
	/* Phone: above the tab bar, clear of the header word mark (QA R2-10). */
	@media (max-width: 899px) {
		.line {
			top: auto;
			bottom: calc(var(--tabbar-h, 65px) + 10px + var(--dock-h, 0px));
		}
	}
	/* The user has to read and use this one: it stands in the page and wraps. */
	.aiw small { display: block; max-width: min(320px, 70vw); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 400; font-size: 11px; color: var(--dim-3, var(--dim-2)); }
	.line.room {
		position: static;
		transform: none;
		pointer-events: auto;
		white-space: normal;
		flex-wrap: wrap;
		width: auto;
		margin: 8px 4px 0;
		padding: 4px 6px 4px 14px;
		border-radius: var(--r-md);
		color: var(--fg);
		font-size: 13px;
		min-height: 40px;
	}
	.why {
		min-height: 36px;
		padding: 0 10px;
		margin-left: auto;
		color: var(--accent-text);
		font-weight: 700;
	}
	.full {
		flex-basis: 100%;
		padding: 0 8px 8px 0;
		font-weight: 400;
		color: var(--dim-1);
	}
	.pulse {
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--accent);
	}
	.pulse.still {
		background: var(--dim-4);
	}
	@media (prefers-reduced-motion: no-preference) {
		.pulse:not(.still) {
			animation: blink 1s ease-in-out infinite;
		}
	}
	@keyframes blink {
		50% {
			opacity: 0.3;
		}
	}
</style>
