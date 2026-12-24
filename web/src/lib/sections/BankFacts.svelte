<script lang="ts">
	// "From the bank": the bank's own words and where the category came from. Closed at first; I opens it.
	import { slide } from 'svelte/transition';
	import Icon from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import { store, M } from '#lib/store.svelte.ts';

	let { t }: { t: any } = $props();
	const name = $derived(M.transactionDisplayName(t, store.merchantNames));
	// Without a name and a category, the bank's text is the only help.
	const open = $derived(store.infoId === t.id || (!t.category && !t.groupKey?.startsWith('payee:')));
	const from: Record<string, string> = {
		txn: 'You, for this payment',
		payee: 'You, for all from this payee',
		custom: 'One of your rules',
		rule: 'The list of Pennywise',
		bill: 'The bill',
		refund: 'The purchase that it pays back',
		transfer: 'A move between your accounts',
		guess: 'The AI',
		alloc: 'The split'
	};
	const remark = $derived(M.transactionNote(t));
	const rows = $derived(
		[
			['Bank text', t.merchant],
			['Name at the bank', t.counterparty && t.counterparty !== name ? t.counterparty : ''],
			['Bank remark', remark],
			['Reference', t.reference],
			['Balance after', t.balance != null ? `₹${M.formatGrouped(t.balance)}` : ''],
			['Recurring', t.recurring?.title],
			['Category from', t.category ? from[t.catSource] : '']
		].filter(([, v]) => v)
	);
	async function copy() {
		try {
			await navigator.clipboard.writeText(t.merchant);
			store.toast('Bank text copied.', '', undefined, 'copy');
		} catch {
			store.toast('The browser did not let it copy.', 'debit', undefined, 'copy');
		}
	}
</script>

<section class="bank">
	<button type="button" class="top" aria-expanded={open} title="I" onclick={() => (store.infoId = open ? null : t.id)}>From the bank <Icon name={open ? 'up' : 'down'} size={14} /></button>
	{#if open}
		<dl transition:slide={{ duration: 180 }}>
			{#each rows as [k, v] (k)}
				<dt>{k}</dt>
				<dd>{v}{#if k === 'Balance after' && t.balanceDerived}<small>worked out, not read from the statement</small>{/if}
					{#if k === 'Bank text'}<span class="copy"><IconBtn icon="copy" label="Copy the bank text" tip="left" onclick={copy} /></span>{/if}</dd>
			{/each}
		</dl>
	{/if}
</section>

<style>
	.bank { border-top: 1px solid var(--sep); }
	.top { display: flex; align-items: center; justify-content: space-between; width: 100%; min-height: 44px; color: var(--dim-1); font-size: 13px; font-weight: 700; text-align: left; }
	@media (hover: hover) { .top:hover { color: var(--fg); } }
	dl { margin: 0 0 4px; display: grid; grid-template-columns: minmax(84px, auto) minmax(0, 1fr); gap: 8px 14px; font-size: 13px; }
	dt { color: var(--dim-2); }
	dd { position: relative; margin: 0; overflow-wrap: anywhere; }
	dt:first-child + dd { padding-right: 40px; min-height: 36px; }
	.copy { position: absolute; top: -8px; right: 0; }
	small { display: block; color: var(--dim-2); font-size: 12px; }
</style>
