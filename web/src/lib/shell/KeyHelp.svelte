<script lang="ts">
	// UX2: "?" opens the keys of the current page (and the global ones).
	import { page } from '$app/state';
	import { store } from '#lib/store.svelte.ts';

	let dialog = $state<HTMLDialogElement>();
	type Key = [string, string];
	const global: Key[] = [
		['Ctrl K', 'command palette: pages, fetch, categories, search'],
		['H', 'hide or show every amount'],
		['?', 'this help']
	];
	const byPage: Record<string, { title: string; keys: Key[] }> = $derived({
		'/': { title: 'Home', keys: store.cashewTracks ? [] : [['R', 'start a review run']] },
		'/transactions': {
			title: 'Transactions',
			keys: [
				['/', 'search'],
				['↑ ↓', 'move between rows'],
				['→ or Enter', 'open the row'],
				['← or Esc', 'close the row (Esc also stops a review run)'],
				['F2', 'edit name, category, note'],
				['I', 'explain where the row came from'],
				...(store.cashewTracks ? [] : ([['R', 'mark reviewed or not']] as Key[])),
				['X or Space', 'select the row (selection mode)']
			]
		},
		'/receipts': {
			title: 'Receipts',
			keys: [
				['/', 'search'],
				['↑ ↓', 'move between bills'],
				['Space', 'peek at the bill'],
				['Enter', 'open the bill'],
				['← →', 'in an open bill: the one before or after'],
				['Esc', 'close what is open']
			]
		}
	});
	const here = $derived(byPage[page.url.pathname] ?? null);

	function keys(e: KeyboardEvent) {
		const el = e.target as HTMLElement | null;
		const typing = !!el && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el.isContentEditable);
		if (e.key !== '?' || typing || e.ctrlKey || e.metaKey || e.altKey) return;
		e.preventDefault();
		if (dialog?.open) dialog.close();
		else dialog?.showModal();
	}
</script>

<svelte:window onkeydown={keys} />

<dialog bind:this={dialog} aria-label="Keyboard keys" onclick={(e) => e.target === dialog && dialog?.close()}>
	<header>
		<h2>Keys</h2>
		<button class="x" aria-label="Close" onclick={() => dialog?.close()}>Esc</button>
	</header>
	{#if here}
		<h3>{here.title}</h3>
		<dl>
			{#each here.keys as [k, d] (k)}<dt><kbd>{k}</kbd></dt><dd>{d}</dd>{/each}
		</dl>
	{/if}
	<h3>Everywhere</h3>
	<dl>
		{#each global as [k, d] (k)}<dt><kbd>{k}</kbd></dt><dd>{d}</dd>{/each}
	</dl>
</dialog>

<style>
	dialog {
		width: min(460px, calc(100vw - 32px));
		padding: 20px 22px;
		border: 0;
		border-radius: var(--r-lg);
		background: var(--raised);
		color: var(--fg);
		box-shadow: var(--elev);
	}
	dialog::backdrop {
		background: rgb(0 0 0 / 0.4);
	}
	header {
		display: flex;
		justify-content: space-between;
		align-items: center;
	}
	h2 {
		margin: 0;
		font-size: 18px;
	}
	h3 {
		margin: 16px 0 8px;
		font-size: 12px;
		font-weight: 700;
		color: var(--dim-3);
		text-transform: uppercase;
		letter-spacing: 0.04em;
	}
	dl {
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 6px 14px;
		margin: 0;
		font-size: 14px;
	}
	dd {
		margin: 0;
		color: var(--dim-1);
	}
	kbd {
		font-family: var(--mono);
		font-size: 12px;
		font-weight: 700;
		padding: 2px 7px;
		border-radius: var(--r-sm);
		background: var(--surface);
		border: 1px solid var(--sep);
		white-space: nowrap;
	}
	.x {
		font-family: var(--mono);
		font-size: 12px;
		padding: 4px 8px;
		border-radius: var(--r-sm);
		background: var(--surface);
		border: 0;
		color: var(--dim-2);
	}
	@keyframes help-in {
		from {
			opacity: 0;
			transform: translateY(10px) scale(0.97);
		}
	}
	@keyframes scrim-in {
		from {
			opacity: 0;
		}
	}
	dialog[open] {
		animation: help-in var(--t-slow) var(--ease-spring);
	}
	dialog[open]::backdrop {
		animation: scrim-in var(--t-mid) var(--ease-out);
	}
	dialog[open] dl > * {
		animation: pw-rise var(--t-slow) var(--ease-out) both;
		animation-delay: 80ms;
	}
</style>
