<script lang="ts">
	// What a person must know before trusting a card's figures: the payments do
	// not add up to the bank's own total, or a newer bill is not read yet.
	import { store, M } from '#lib/store.svelte.ts';
	import { differenceText, differenceWhy, paymentNotes, unreadText } from '#lib/bills.ts';
	import { filterToQuery } from '#lib/urlFilter.ts';
	import Button from '#lib/ui/Button.svelte';
	import Ask from '#lib/ui/Ask.svelte';
	import CardDays from './CardDays.svelte';
	import Money from '#lib/ui/Money.svelte';

	let { card }: { card: any } = $props();
	const differs = $derived(differenceText(card));
	const unread = $derived(unreadText(card));
	const rows = $derived('/transactions?' + filterToQuery({ ...M.defaultFilter(), accounts: [`${card.bank}|credit|${card.last4}`] }));

	function accept() {
		store.acceptBankFigure(card.accountId);
	}
</script>

{#if differs}
	<div class="note differs" role="note">
		<p><b><Money text={differs} /></b><br /><span class="why">{differenceWhy(card)}</span></p>
		<div class="acts">
			<a href={rows}>See the payments</a>
			<Ask text="Use {card.bank}'s figure for ••{card.last4}? The starting balance of this card changes, so that the payments add up to it. No payment changes." yes="Use the figure" onyes={accept}>{#snippet children(ask)}<Button small kind="quiet" onclick={ask}>Use {card.bank}'s figure</Button>{/snippet}</Ask>
		</div>
	</div>
{/if}
{#each paymentNotes(card) as [what, why] (what)}
	<div class="note differs" role="note">
		<p><b>{what}</b><br /><span class="why">{why}</span></p>
		<div class="acts"><a href={rows}>See the payments</a></div>
	</div>
{/each}
{#if !card.billingDay && !card.dueDate}
	<div class="note" role="note">
		<p>The bill days of this card are not known. The bank's page did not show them.</p>
		<div class="acts"><CardDays {card} label="Set bill days" /></div>
	</div>
{/if}
{#if unread}<p class="note" role="note">{unread}</p>{/if}

<style>
	.why { color: var(--dim-2); }
	.note {
		margin: 0;
		padding: 10px 12px;
		border-radius: var(--r-md);
		background: var(--raised);
		font-size: 13px;
		line-height: 1.45;
		color: var(--fg);
		text-align: left;
		white-space: normal;
	}
	.differs {
		background: color-mix(in srgb, var(--pending) 14%, transparent);
	}
	.note p {
		margin: 0;
		max-width: 70ch;
	}
	.acts {
		display: flex;
		flex-wrap: wrap;
		gap: 4px 18px;
		margin-top: 4px;
	}
	.acts a,
	.acts :global(button.open) {
		display: inline-flex;
		align-items: center;
		min-height: 32px;
		padding: 0;
		border: 0;
		background: none;
		font: inherit;
		font-weight: 700;
		color: var(--accent-text);
		text-decoration: none;
	}
	@media (hover: hover) { .acts a:hover {
		text-decoration: underline;
		text-underline-offset: 3px;
	} }
	@media (max-width: 899px) {
		.acts a {
			min-height: 44px;
		}
	}
</style>
