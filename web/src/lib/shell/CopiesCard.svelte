<script lang="ts">
	// Payments saved twice in two wordings: fix them, and pick one copy of each
	// pair where both copies have the user's edits. Used in Settings and
	// Transactions; Settings also has "Find transfers" here.
	import { store } from '#lib/store.svelte.ts';
	let { transfers = false }: { transfers?: boolean } = $props();
</script>

	<h2 class="title">Payments saved twice</h2>
	<p class="cap dim1">A bank can word one payment two ways, so it was saved twice. This keeps one of each: the copy with your category, note, split or bill. Undo brings a copy back.</p>
	<span class="buttons"><button class="cbtn" onclick={() => store.fixCopies()}>Fix copies</button></span>
	{#each store.copiesLeft as p (p.a.id)}
		<div class="pair">
		<p class="cap dim1">Both copies have your edits. Check they are one payment, then keep one:</p>
		{#each [[p.a, p.b], [p.b, p.a]] as [me, other] (me.id)}
			<div class="copy">
			<div class="what">
				<b>{me.text}</b>
				<span class="cap dim1">{me.account ? `${me.account} · ` : ''}{me.day} · ₹{(Math.abs(me.amount_minor) / 100).toLocaleString('en-IN', { minimumFractionDigits: 2 })}{me.category ? ` · ${me.category}` : ''}{me.note ? ` · note: ${me.note}` : ''}{me.split ? ' · split' : ''}{me.bill ? ' · bill' : ''}</span>
			</div>
			<button class="cbtn" onclick={() => store.keepCopy(me.id, other.id)}>Keep this</button>
			</div>
		{/each}
		</div>
	{/each}
	{#if transfers}
		<h2 class="title second">Transfers</h2>
		<p class="cap dim1">Money that moves between your own accounts is not spending. Every fetch looks for it. This looks at all your payments again.</p>
		<span class="buttons"><button class="cbtn" disabled={store.findingTransfers} onclick={() => store.findTransfers()}>{store.findingTransfers ? 'Looking…' : 'Find transfers'}</button></span>
	{/if}

<style>
	.second {
		margin-top: 18px;
	}
	.title {
		margin: 0 0 4px;
		font-size: 15px;
		font-weight: 700;
	}
	.cbtn {
		min-height: 36px;
		padding: 0 14px;
		border: 0;
		border-radius: var(--r-lg, 12px);
		font: inherit;
		font-size: 13px;
		font-weight: 700;
		white-space: nowrap;
		color: inherit;
		background: var(--chip);
		cursor: pointer;
	}
	.cbtn:hover {
		background: var(--chip-hover);
	}
	.buttons {
		display: block;
		margin-top: 8px;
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
