<script lang="ts">
	// What this device saw on a photo that the server did not read yet: its state, then the shop, the day,
	// the total and the payment that fits. The user can link that payment; nothing else is saved from here.
	import { store, M } from '#lib/store.svelte.ts';
	import type { Look } from '#lib/read/looks.svelte.ts';
	import { splits } from '#lib/read/splits.svelte.ts';
	import { NO_READER } from '#lib/read/here.ts';
	import { lookWords } from './first-look.ts';
	import Button from '#lib/ui/Button.svelte';
	import Icon from '#lib/ui/Icon.svelte';

	let { look, id = '', linked = '', shop = true, onlink }: {
		look: Look | undefined;
		/** The photo: its items can be shared out now. */
		id?: string;
		/** The payment that the user picked. */
		linked?: string;
		/** Say the shop too (left out where it is the title already). */
		shop?: boolean;
		/** '' takes it off; left out: the link is shown somewhere else. */
		onlink?: (txn: string) => void;
	} = $props();
	const w = $derived(lookWords(look));
	const held = $derived(splits.at[id]);
	const t = $derived.by(() => {
		const id = linked || look?.first?.payment;
		return id ? store.transactions.find((x: any) => x.id === id) : null; // eslint-disable-line @typescript-eslint/no-explicit-any
	});
</script>

{#if look && (w.text || w.facts || (shop && look.first?.shop)) && look.why !== NO_READER}
	<p class="look" role="status">
		{#if look.state === 'done'}{#if shop && look.first?.shop}<b>{look.first.shop}</b>{/if}<span>{w.facts}{w.facts ? ' · ' : ''}<i>first look, not checked</i></span>
		{:else}<span>{w.text}</span>{/if}
	</p>
{/if}
{#if id && (held || look?.paper?.items.length)}
	<div><Button kind="tonal" href="/split/photo/{id}"><Icon name="users" size={16} /> {held ? `Your split · ${held.draft.people.length + 1} people` : `Split ${look!.paper!.items.length} ${look!.paper!.items.length === 1 ? 'item' : 'items'}`}</Button></div>
{/if}
{#if t && onlink}
	<div class="pay">
		<span><small>{linked ? 'Goes to this payment' : 'Fits this payment'}</small><b>{M.transactionDisplayName(t, store.merchantNames)}</b> <span class="amt">{M.formatAmount(t)}</span> <small>{M.formatDate(t.date)}</small></span>
		{#if linked}<Button kind="quiet" onclick={() => onlink('')}>Take off</Button>{:else}<Button onclick={() => onlink(t.id)}><Icon name="link" size={16} /> Link</Button>{/if}
	</div>
{/if}

<style>
	.look { margin: 0; display: grid; gap: 2px; font-size: 13px; line-height: 1.45; color: var(--dim-2); overflow-wrap: anywhere; }
	b { color: var(--fg); font-size: 14px; }
	i { font-style: normal; opacity: 0.8; }
	small { font-size: 13px; }
	.pay { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 10px; border-radius: var(--radius); background: var(--raised); font-size: 13px; color: var(--dim-2); }
	.pay > span { min-width: 0; overflow-wrap: anywhere; }
	.pay small:first-child { display: block; }
	.amt { color: var(--fg); font-variant-numeric: tabular-nums; }
	.amt, .pay small { white-space: nowrap; }
</style>
