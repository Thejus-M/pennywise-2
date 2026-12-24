<script lang="ts">
	import { day, rupees } from '#lib/format.ts';
	// Payments saved twice in two wordings: fix them, and pick one copy of each
	// pair where both copies have the user's edits. Used in Settings and
	// Transactions.
	import Button from '#lib/ui/Button.svelte';
	import { store } from '#lib/store.svelte.ts';
</script>

	<h2 class="title">Payments saved twice</h2>
	<p class="cap dim1">A bank can word one payment two ways, so it was saved twice. This keeps one of each: the copy with your category, note, split or bill. Undo brings a copy back.</p>
	<Button onclick={() => store.fixCopies()}>Find and hide copies</Button>
	{#each store.copiesLeft as p (p.a.id)}
		<div class="pair">
		<p class="cap dim1">Both copies have your edits. Check they are one payment, then keep one:</p>
		{#each [[p.a, p.b], [p.b, p.a]] as [me, other] (me.id)}
			<div class="copy">
			<div class="what">
				<b>{me.text}</b>
				<span class="cap dim1">{me.account ? `${me.account} · ` : ''}{day(me.day)} · {rupees(me.amount_minor / 100)}{me.category ? ` · ${me.category}` : ''}{me.note ? ` · note: ${me.note}` : ''}{me.split ? ' · split' : ''}{me.bill ? ' · bill' : ''}</span>
			</div>
			<Button small onclick={() => store.keepCopy(me.id, other.id)}>Keep this</Button>
			</div>
		{/each}
		</div>
	{/each}

<style>
	.cap {
		margin: 0 0 10px;
	}
	.title {
		margin: 0 0 4px;
		font-size: 15px;
		font-weight: 700;
	}
	.pair {
		margin-top: 12px;
		padding-top: 10px;
		border-top: 1px solid var(--sep);
	}
	.copy {
		display: flex;
		gap: 10px;
		align-items: center;
		justify-content: space-between;
		padding: 6px 0;
	}
	.what {
		display: grid;
		gap: 2px;
		min-width: 0;
		overflow-wrap: anywhere;
	}
</style>
