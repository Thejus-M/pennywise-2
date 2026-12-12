<!-- The local model's category guess for one payment: Use it, Every <payee>
     (teaches a payee rule, the same as the review run), or No. Never applied
     without a tap. -->
<script lang="ts">
	import { api, message } from './api.ts';
	import CatRing from './CatRing.svelte';
	import { buzz } from './haptics.ts';
	import { categoryLabel, ledger, run } from './ledger.svelte.ts';

	let {
		guess,
		payee = null,
		ondone
	}: { guess: { txn_id: string; category_id: string; model: string }; payee?: string | null; ondone?: () => void } = $props();
	let busy = $state(false);
	let error = $state('');

	async function act(kind: 'use' | 'every' | 'no') {
		busy = true;
		error = '';
		try {
			const label = categoryLabel(guess.category_id);
			if (kind === 'use') await run('txn.categorise', { id: guess.txn_id, category_id: guess.category_id }, label);
			else if (kind === 'every') await run('payee.teach', { txn_id: guess.txn_id, category_id: guess.category_id }, `Every ${payee} payment: ${label}`);
			else {
				await api('/guess/dismiss', { body: { txn_id: guess.txn_id } });
				ledger.seq++;
			}
			buzz(kind === 'no' ? 'tap' : 'success');
			ondone?.();
		} catch (e) {
			buzz('warn');
			error = message(e);
		} finally {
			busy = false;
		}
	}
</script>

<section class="guess" aria-label="Category guess">
	<CatRing id={guess.category_id} size={40} badge={false} />
	<div class="what">
		<span class="muted small">Looks like</span>
		<b>{categoryLabel(guess.category_id)}</b>
	</div>
	<div class="acts">
		<button class="use" disabled={busy} onclick={() => act('use')}>Use it</button>
		{#if payee}<button disabled={busy} onclick={() => act('every')}>Every {payee}</button>{/if}
		<button class="no" disabled={busy} aria-label="Not this category" onclick={() => act('no')}>No</button>
	</div>
	<p class="muted tiny">Guessed on this computer by {guess.model}. Nothing left this machine.</p>
	{#if error}<p class="err" role="alert">{error}</p>{/if}
</section>

<style>
	.guess {
		display: grid;
		grid-template-columns: auto 1fr;
		align-items: center;
		gap: var(--s-1) var(--s-3);
		padding: var(--s-3);
		margin: var(--s-2) 0;
		border-radius: var(--radius);
		background: var(--surface);
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 45%, transparent);
	}
	.what {
		display: grid;
		min-width: 0;
	}
	.what b {
		overflow-wrap: anywhere;
	}
	.acts {
		grid-column: 1 / -1;
		display: flex;
		flex-wrap: wrap;
		gap: var(--s-2);
	}
	.acts button {
		min-height: 44px;
		padding: 0 var(--s-3);
		border-radius: 999px;
		background: var(--bg);
		color: var(--fg);
	}
	.acts .use {
		background: var(--accent);
		color: var(--on-accent);
		font-weight: 700;
		flex: 1;
	}
	.tiny {
		grid-column: 1 / -1;
		font-size: 0.72rem;
		margin: 0;
	}
	.err {
		grid-column: 1 / -1;
		color: var(--out);
		margin: 0;
	}
</style>
