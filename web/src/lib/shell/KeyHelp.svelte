<script lang="ts">
	// UX2: "?" opens the keys of the current page (and the global ones).
	import { page } from '$app/state';
	import { store } from '#lib/store.svelte.ts';
	import Sheet from '#lib/ui/Sheet.svelte';

	let open = $state(false);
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
				['→ or Enter, again', 'go into the open payment (Esc comes back)'],
				['C', 'change the category'],
				['1 … 6', 'in the picker: take a likely category'],
				['N', 'write a note'],
				['F2', 'change the name'],
				['B', 'open its bill'],
				['I', 'show what the bank says'],
				...(store.cashewTracks ? [] : ([['R', 'mark reviewed or not'], ['S', 'in a review run: skip']] as Key[])),
				['X', 'tick the payment (Shift: all up to it)'],
				['Ctrl A', 'while you tick: tick all']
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
		open = !open;
	}
</script>

<svelte:window onkeydown={keys} />

{#if open}
<Sheet title="Keys" onclose={() => (open = false)}>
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
</Sheet>
{/if}

<style>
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
</style>
