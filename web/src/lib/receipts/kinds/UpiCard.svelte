<script lang="ts">
	// The UPI slip in an opened payment: all that the screen of the app says, in half the height of the slip.
	// A tap opens the slip with its photo, where each value can be corrected.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { rupees } from '#lib/format.ts';
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { spaced } from '../kinds.ts';

	let { receipt, txn = null }: { receipt: any; txn?: any } = $props();
	const u = $derived(receipt.upi ?? {});
	/** The bank's own text holds the same number: this is certainly the payment. */
	const same = $derived(!!u.ref && !!txn && [txn.merchant, txn.refNo, txn.raw].some((x) => String(x ?? '').includes(u.ref)));
	const failed = $derived(/^(fail|declin)/i.test(u.status ?? ''));
	const when = $derived([receipt.date ? M.formatDate(receipt.date) : '', u.time ? M.formatClock(u.time) : ''].filter(Boolean).join(', '));
	const facts = $derived([['When', when], ['App', u.app]].filter(([, v]) => v));
</script>

<button type="button" class="upi" onclick={() => store.openViewer(receipt.id)} aria-label="UPI payment{receipt.merchant ? ` to ${receipt.merchant}` : ''}. Open the photo">
	<span class="top">
		<span class="ic"><Icon name="phone" size={18} /></span>
		<span class="who"><small>{receipt.merchant ? 'Paid to' : 'UPI payment'}</small>{#if receipt.merchant}<b>{receipt.merchant}</b>{/if}{#if u.vpa}<span class="dim">{u.vpa}</span>{/if}</span>
		{#if receipt.total != null}<b class="num">{rupees(receipt.total)}</b>{/if}
		<Icon name="right" size={14} />
	</span>
	{#if failed}<span class="bad"><Icon name="warning" size={14} /> The app says this payment failed</span>{/if}
	{#if u.remark}<span class="remark"><Icon name={u.remark_is === 'item' ? 'tag' : 'note'} size={14} />{u.remark}</span>{/if}
	{#if facts.length || u.ref}
		<span class="facts">
			{#each facts as [k, v] (k)}<span class="fact"><small>{k}</small>{v}</span>{/each}
			{#if u.ref}<span class="fact"><small>UPI transaction ID</small><span class="ref">{spaced(u.ref)}{#if same}<span class="good" title="The bank has the same ID"><Icon name="checkcircle" size={14} /><span class="sr-only">The bank has the same ID</span></span>{/if}</span></span>{/if}
		</span>
	{/if}
</button>

<style>
	.upi { display: grid; grid-template-columns: minmax(0, 1fr); gap: 10px; width: 100%; padding: 12px 14px; border-radius: var(--r-lg); background: var(--chip); color: var(--fg); text-align: left; }
	@media (hover: hover) { .upi:hover { background: var(--chip-hover); } }
	.top { display: flex; align-items: center; gap: 11px; min-width: 0; }
	.top > :global(svg) { flex: none; color: var(--dim-2); }
	.ic { flex: none; display: grid; place-items: center; width: 36px; height: 36px; border-radius: 50%; background: var(--surface); color: var(--credit); }
	.who { flex: 1; min-width: 0; display: grid; }
	.who b { font-size: 15px; line-height: 20px; overflow-wrap: anywhere; }
	.dim { color: var(--dim-2); font-size: 13px; line-height: 18px; overflow-wrap: anywhere; }
	small { color: var(--dim-2); font-size: 12px; line-height: 16px; font-weight: 500; }
	.num { flex: none; font-size: 16px; }
	.remark { display: flex; align-items: center; gap: 8px; padding: 7px 10px; border-radius: var(--r-md); background: var(--surface); font-size: 14px; overflow-wrap: anywhere; }
	.remark :global(svg) { flex: none; color: var(--dim-2); }
	.facts { display: flex; flex-wrap: wrap; gap: 8px 22px; }
	.fact { display: grid; font-size: 13.5px; line-height: 19px; font-variant-numeric: tabular-nums; }
	.ref, .bad { display: inline-flex; align-items: center; gap: 6px; }
	.good { display: grid; color: var(--credit); }
	.bad { color: var(--debit); font-size: 13px; font-weight: 600; }
</style>
