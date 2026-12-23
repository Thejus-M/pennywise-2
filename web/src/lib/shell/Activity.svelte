<script lang="ts">
	import Icon from '#lib/ui/Icon.svelte';
	// The running fetch, on every page: "HDFC: message" with Cancel, or the
	// last error. The QR and OTP steps open LoginDialog.
	import { store } from '#lib/store.svelte.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import { ago } from '#lib/insights.ts';
	import { rise } from '#lib/motion.ts';

	const runBank = $derived(store.banks.find((b) => b.id === store.running));
	const status = $derived(store.running ? store.fetchStatus[store.running] : null);
	const errorBank = $derived(!store.running ? store.banks.find((b) => store.fetchStatus[b.id]?.stage === 'error') : undefined);
	let dismissed = $state('');
	const errorKey = $derived(errorBank ? errorBank.id + (store.fetchStatus[errorBank.id]?.updated ?? '') : '');
	let watching = $state(false);
</script>

{#if !runBank && !(errorBank && errorKey !== dismissed) && store.snap && (store.partial || store.offline || (store.refreshing && store.cachedAt))}
	<div class="line" role="status" aria-live="polite" transition:rise={{ y: 10, scale: 0.96, duration: 260 }}>
		<span class="pulse" class:still={store.offline}></span>
		{#if store.offline}
			Can't reach pennywise at {location.host} · showing data saved {ago(store.cachedAt, store.now)}. Changes and photo uploads do not work until it is back.
		{:else if store.partial}
			Showing the last 60 days · loading the rest…
		{:else}
			Showing saved data from {ago(store.cachedAt, store.now)} · updating…
		{/if}
	</div>
{:else if runBank}
	<div class="bar" role="status" aria-live="polite">
		<BankMark bank={runBank.txdb} size={14} />
		<span class="msg" class:debit={status?.stage === 'error'}><b>{runBank.label}</b> {status?.message || 'starting…'}</span>
		<span class="progress" aria-hidden="true"></span>
		{#if status?.screen}<button class="btn" onclick={() => (watching = !watching)}>{watching ? 'Hide' : 'Watch'}</button>{/if}
		<button class="btn" onclick={() => store.cancelFetch()}>Cancel</button>
	</div>
	{#if watching && status?.screen}
		<!-- What the fetcher's browser shows now (only while a fetch runs). -->
		<img class="live" src="/api/v1/jobs/current/screen?n={status.screen}" alt="The bank's page, as the fetch sees it" />
	{/if}
{:else if errorBank && errorKey !== dismissed}
	<div class="bar error" role="alert">
		<BankMark bank={errorBank.txdb} size={14} />
		<span class="msg"><b>{errorBank.label} fetch failed:</b> {store.fetchStatus[errorBank.id]?.message}</span>
		<button class="btn" onclick={() => store.startFetch(errorBank.id)}>Try again</button>
		<button class="x" aria-label="Dismiss" onclick={() => (dismissed = errorKey)}><Icon name="close" /></button>
	</div>
{:else if store.aiRun}
	<div class="line ai" role="status" aria-live="polite" transition:rise={{ y: 10, scale: 0.96, duration: 260 }}>
		<span class="pulse"></span>
		AI is looking at your payments{store.aiRun.total ? ` · ${store.aiRun.done} of ${store.aiRun.total}` : '…'}
	</div>
{/if}

<style>
	/* A floating pill: it takes no room in the page, so it cannot push the
	   content down and back (QA R1-11). Taps go through it. */
	.line {
		position: fixed;
		top: calc(6px + env(safe-area-inset-top));
		left: 50%;
		transform: translateX(-50%);
		z-index: 30;
		pointer-events: none;
		white-space: nowrap;
		box-shadow: 0 2px 10px rgb(0 0 0 / 0.25);
		display: flex;
		align-items: center;
		gap: 8px;
		width: fit-content;
		margin: 0;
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
			bottom: calc(65px + 10px + env(safe-area-inset-bottom));
		}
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
	.bar {
		position: relative;
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 10px 14px;
		border-radius: var(--r-lg);
		background: var(--accent-container);
		color: var(--accent-text);
		font-size: 14px;
		overflow: hidden;
	}
	.bar.error {
		background: var(--debit-container);
		color: var(--fg);
	}
	.msg {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.progress {
		position: absolute;
		left: 0;
		bottom: 0;
		height: 3px;
		width: 30%;
		background: var(--accent);
		border-radius: 3px;
		animation: run 1.4s var(--ease) infinite;
	}
	@keyframes run {
		from {
			transform: translateX(-100%);
		}
		to {
			transform: translateX(340%);
		}
	}
	.btn {
		font-weight: 700;
		padding: 6px 12px;
		border-radius: var(--r-md);
		background: rgb(var(--fg-rgb) / 0.08);
		min-height: 36px;
	}
	.btn:hover {
		background: rgb(var(--fg-rgb) / 0.14);
	}
	.x {
		display: inline-grid;
		place-items: center;
		font-size: 20px;
		padding: 0 8px;
		min-height: 36px;
		color: var(--dim-1);
	}
	.live {
		display: block;
		width: min(560px, 92vw);
		margin: 6px auto 0;
		border-radius: 10px;
		border: 1px solid var(--line, #333);
	}
</style>
