<script lang="ts">
	// The payment of a bill, above it and joined to it by a line. `guess`: a
	// payment that looks right and waits for a yes.
	import { store, M } from '#lib/store.svelte.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import { dateNote } from './bill-list.ts';

	let { receipt, txn, guess = false, onopen }: { receipt: any; txn: any; guess?: boolean; onopen: () => void } = $props();
	// A ticket is paid weeks before its day, and a salary slip often has no day: the bill's day says nothing there.
	const note = $derived(receipt.kind === 'bill' || receipt.kind === 'upi' ? dateNote(receipt.date, txn.date) : '');
	const off = $derived(receipt.total != null ? Math.round((Math.abs(txn.amount) - Math.abs(receipt.total)) * 100) / 100 : 0);
</script>

<div class="pay" class:guess>
	<div class="card2">
		<button type="button" class="open" onclick={onopen} title="Open this payment">
			<CatAvatar category={txn.category} sub={txn.subcategory} amount={txn.amount} size={36} />
			<span class="info">
				<span class="name">{M.transactionDisplayName(txn, store.merchantNames)}</span>
				<span class="sub"><BankMark bank={txn.bank} size={10} />••{txn.last4} · {M.formatDate(txn.date)}</span>
				{#if note || Math.abs(off) >= 0.5}<span class="odd">{[note, Math.abs(off) >= 0.5 ? `₹${M.formatGrouped(Math.abs(off))} ${off > 0 ? 'more' : 'less'} than the bill` : ''].filter(Boolean).join(', ')}</span>{/if}
			</span>
			<span class="num amt">{M.formatAmount(txn)}</span>
		</button>
		{#if !guess}<IconBtn icon="unlink" label="Unlink" tip="left" onclick={() => store.unlinkReceipt(receipt.id)} />{/if}
	</div>
	<div class="join"><i></i><span><Icon name={guess ? 'question' : 'link'} size={12} />{guess ? 'Is this the payment?' : 'Linked'}</span><i></i></div>
	{#if guess}
		<div class="ask">
			<button type="button" class="btn yes" onclick={() => store.confirmReceipt(receipt.id, txn.id)}><Icon name="check" size={16} /> Yes, link it</button>
			<button type="button" class="btn" onclick={() => store.unlinkReceipt(receipt.id)}><Icon name="close" size={16} /> No</button>
		</div>
	{/if}
</div>

<style>
	.pay { display: grid; }
	.card2 { display: flex; align-items: center; gap: 4px; padding: 4px 8px 4px 4px; border-radius: var(--r-lg); background: var(--surface); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--credit) 40%, transparent); }
	.guess .card2 { padding-right: 4px; background: none; box-shadow: none; outline: 1.5px dashed color-mix(in srgb, var(--pending) 60%, transparent); outline-offset: -1.5px; }
	.open { flex: 1; min-width: 0; display: flex; align-items: center; gap: 12px; padding: 7px 10px; border-radius: var(--r-md); text-align: left; }
	@media (hover: hover) { .open:hover { background: var(--fill-hover); } }
	.info { flex: 1; min-width: 0; display: grid; }
	.name { font-size: 14px; font-weight: 650; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.sub { display: flex; align-items: center; gap: 4px; font-size: 12.5px; color: var(--dim-2); white-space: nowrap; }
	.odd { font-size: 12.5px; font-weight: 600; color: var(--pending); }
	.amt { font-size: 15px; font-weight: 700; white-space: nowrap; }
	.join { display: grid; justify-items: center; color: var(--credit); }
	.guess .join { color: var(--pending); }
	.join i { width: 2px; height: 9px; background: currentColor; transform-origin: top; animation: grow 260ms var(--ease-out) both; }
	.join i:last-child { animation-delay: 160ms; }
	.join span { display: inline-flex; align-items: center; gap: 5px; padding: 2px 10px; border-radius: var(--r-pill); background: var(--credit-container); font-size: 12px; font-weight: 700; }
	.guess .join span { background: color-mix(in srgb, var(--pending) 16%, transparent); }
	.guess .join i:last-child { display: none; }
	@keyframes grow { from { transform: scaleY(0); } }
	.ask { display: flex; gap: 8px; justify-content: center; padding: 10px 0 4px; }
	.btn { display: inline-flex; align-items: center; gap: 7px; min-height: 40px; padding: 0 16px; border-radius: var(--r-md); background: var(--chip); font-size: 14px; font-weight: 700; }
	.btn:hover { background: var(--chip-hover); }
	.btn.yes { background: var(--credit-container); color: var(--credit); }
	@media (prefers-reduced-motion: reduce) { .join i { animation: none; } }
</style>
