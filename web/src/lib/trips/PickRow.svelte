<script lang="ts">
	// One payment in "Add payments": the same details as a transaction row (category icon, name, bank and
	// account, category, note, date, amount) with an Add check at the end.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { store, M } from '#lib/store.svelte.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	let { t, checked, onchange }: { t: any; checked: boolean; onchange: (on: boolean) => void } = $props();
	const name = $derived(M.transactionDisplayName(t, store.merchantNames));
	const account = $derived(M.accountChipText(t, store.cardOverviews, store.accountNames));
	const network = $derived(M.cardNetwork(t, store.cardOverviews));
	const note = $derived(store.txnNotes[t.id] || '');
	const cost = $derived(Math.max(0, (t.split ? t.split.myShare : -t.amount) - (t.refundedAmount || 0)));
</script>

<label class="pick" class:on={checked}>
	<CatAvatar category={t.category} sub={t.subcategory} amount={t.amount} />
	<span class="mid">
		<span class="nm">{name}</span>
		<span class="meta">{#if network}<NetworkMark {network} size={10} />{/if}<BankMark bank={t.bank} size={10} /> {account} · {t.category || 'Uncategorized'}{t.subcategory ? ' · ' + t.subcategory : ''}</span>
		{#if note}<span class="note">{note}</span>{/if}
	</span>
	<span class="right">
		<span class="amt">−₹{M.formatGrouped(cost)}</span>
		<span class="date">{M.formatShortDate(t.date, true)}</span>
	</span>
	<input type="checkbox" {checked} onchange={(e) => onchange(e.currentTarget.checked)} aria-label="Add {name} to the trip" />
</label>

<style>
	.pick { display: grid; grid-template-columns: auto minmax(0, 1fr) auto auto; align-items: center; gap: 12px; min-height: 60px; padding: 6px 8px; border-radius: var(--r-lg); cursor: pointer; }
	@media (hover: hover) { .pick:hover { background: var(--fill-hover); } }
	.pick.on { background: var(--row-selected); }
	.mid { display: grid; min-width: 0; }
	.nm { font-size: 14px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.meta { display: flex; align-items: center; gap: 4px; color: var(--dim-2); font-size: 12px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
	.note { color: var(--mark-note); font-size: 12px; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
	.right { display: grid; justify-items: end; }
	.amt { font-family: var(--mono); font-weight: 700; font-size: 14px; color: var(--debit); white-space: nowrap; }
	.date { color: var(--dim-2); font-size: 12px; white-space: nowrap; }
	input { width: 20px; height: 20px; margin: 0; accent-color: var(--accent); }
</style>
