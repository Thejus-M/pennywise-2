<script lang="ts">
	// "It paid a card bill": which card? The card's own side comes with its next fetch.
	import { store } from '#lib/store.svelte.ts';
	import Button from '#lib/ui/Button.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';

	let { id, onclose }: { id: string; onclose: () => void } = $props();
	const pick = (card: string) => {
		onclose();
		void store.markCardBill(id, card);
	};
</script>

<section>
	<div class="top"><h3>Which card did it pay?</h3><Button small kind="quiet" onclick={onclose}>Cancel</Button></div>
	<div class="cards">
		{#each store.cardList as c (c.accountId)}
			<button type="button" disabled={store.offline} onclick={() => pick(c.accountId)}>
				{#if c.network}<NetworkMark network={c.network} size={16} />{:else}<BankMark bank={c.bank} size={18} />{/if}
				<span>{c.bank} ••{c.last4}</span>
			</button>
		{/each}
		<button type="button" disabled={store.offline} onclick={() => pick('')}><span>{store.cardList.length ? 'Another card' : 'A card that is not here'}</span></button>
	</div>
</section>

<style>
	section { display: grid; gap: 8px; }
	.top { display: flex; align-items: center; justify-content: space-between; gap: 8px; }
	h3 { margin: 0; font-size: 15px; font-weight: 600; color: var(--fg); }
	.cards { display: flex; flex-wrap: wrap; gap: 8px; }
	.cards button { display: inline-flex; align-items: center; gap: 8px; min-height: 44px; padding: 0 14px; border: 0; border-radius: var(--r-lg); background: var(--chip); color: var(--fg); font: inherit; font-size: 14px; font-weight: 600; cursor: pointer; }
	@media (hover: hover) { .cards button:hover { background: var(--chip-hover); } }
	.cards button:disabled { opacity: 0.5; cursor: default; }
</style>
