<script lang="ts">
	// Pick the bill that is part of this one: the nearest days first, or a search.
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import ReceiptRow from './ReceiptRow.svelte';
	import { joinCandidates, matches } from './bill-list.ts';

	let { receipt, onpick, oncancel }: { receipt: any; onpick: (id: string) => void; oncancel: () => void } = $props();
	let q = $state('');
	const byId = $derived(new Map(store.transactions.map((t: any) => [t.id, t])));
	const txnOf = (r: any): any => (r.transactionId ? (byId.get(r.transactionId) ?? null) : null);
	const payee = (t: any) => (t ? M.transactionDisplayName(t, store.merchantNames) : '');
	const all = $derived(joinCandidates(receipt, store.receipts));
	const list = $derived((q.trim() ? all.filter((r) => matches({ r, txn: txnOf(r) }, q, payee(txnOf(r)))) : all).slice(0, 12));
</script>

<section class="picker" aria-label="Join with another bill">
	<header>
		<h3>Which bill is part of this one?</h3>
		<IconBtn icon="close" label="Close" tip="left" onclick={oncancel} />
	</header>
	<label class="search">
		<Icon name="search" size={16} />
		<input bind:value={q} placeholder="Shop, item or amount" aria-label="Search bills" onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); if (q) q = ''; else oncancel(); } }} />
	</label>
	<ul>
		{#each list as r (r.id)}
			<li><ReceiptRow {r} txn={txnOf(r)} wide={false} open={false} verb="Join" onopen={() => onpick(r.id)} /></li>
		{:else}
			<li class="none">{q ? 'No bill matches that.' : 'There is no other bill to join.'}</li>
		{/each}
	</ul>
</section>

<style>
	.picker { display: grid; gap: 8px; padding: 10px 10px 8px; border-radius: var(--r-lg); background: var(--surface); box-shadow: inset 0 0 0 1px var(--hairline); }
	header { display: flex; align-items: center; justify-content: space-between; padding-left: 6px; }
	h3 { margin: 0; font-size: 15px; font-weight: 700; }
	.search { display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 12px; border-radius: var(--r-md); background: var(--raised); color: var(--dim-2); }
	.search:focus-within { box-shadow: inset 0 0 0 1px var(--accent); }
	.search input { flex: 1; min-width: 0; height: 100%; border: 0; background: none; font-size: 14px; color: var(--fg); }
	ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 2px; max-height: 420px; overflow: auto; overscroll-behavior: contain; }
	.none { padding: 10px 8px; font-size: 13px; color: var(--dim-2); }
</style>
