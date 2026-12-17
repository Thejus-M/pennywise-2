<script lang="ts">
	// Pick the transaction a receipt paid for: payments within 3 days of the
	// receipt's date, closest amount first. Search reaches any payment.
	import { store, M } from '#lib/store.svelte.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';

	let { receipt, onpick, oncancel }: { receipt: any; onpick: (txnId: string) => void; oncancel: () => void } = $props();
	let q = $state('');

	const dayDiff = (a: string, b: string) => Math.abs((new Date(a).getTime() - new Date(b).getTime()) / 86_400_000);
	const taken = $derived(new Set(Object.keys(store.receiptByTxn)));
	const list = $derived.by(() => {
		const total = Math.abs(Number(receipt.total) || 0);
		const s = q.trim().toLowerCase();
		const rows = store.transactions.filter((t: any) => {
			if (t.amount >= 0 || taken.has(t.id) || t.transferId || t.transferSelf) return false;
			if (s) return M.transactionDisplayName(t, store.merchantNames).toLowerCase().includes(s) || String(Math.abs(t.amount)).includes(s);
			return receipt.date ? dayDiff(t.date, receipt.date) <= 3 : true;
		});
		return rows
			.map((t: any) => ({ t, diff: Math.abs(Math.abs(t.amount) - total), days: receipt.date ? dayDiff(t.date, receipt.date) : 0 }))
			.sort((a: any, b: any) => a.diff - b.diff || a.days - b.days)
			.slice(0, 14);
	});
</script>

<div class="picker">
	<div class="head">
		<b>Which payment was this receipt for?</b>
		<button class="x" onclick={oncancel}>Cancel</button>
	</div>
	<input bind:value={q} placeholder="Search payee or amount" aria-label="Search payments" />
	{#if list.length === 0}
		<p class="none">No payment within 3 days of this receipt. Search to find another one.</p>
	{/if}
	<ul>
		{#each list as c (c.t.id)}
			{@const network = M.cardNetwork(c.t, store.cardOverviews)}
			<li>
				<button class:exact={c.diff < 0.5} onclick={() => onpick(c.t.id)}>
					<CatAvatar category={c.t.category} amount={c.t.amount} size={26} />
					<span class="info">
						<span class="name">{M.transactionDisplayName(c.t, store.merchantNames)}</span>
						<span class="sub">{#if network}<NetworkMark {network} size={10} />{/if}<BankMark bank={c.t.bank} size={10} /> {M.formatDate(c.t.date)} · ••{c.t.last4}{c.diff < 0.5 ? ' · same amount' : ''}</span>
					</span>
					<span class="num amt">{M.formatAmount(c.t)}</span>
				</button>
			</li>
		{/each}
	</ul>
</div>

<style>
	.picker {
		display: grid;
		gap: 8px;
	}
	.head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		font-size: 14px;
	}
	.x {
		font-size: 13px;
		font-weight: 600;
		color: var(--dim-1);
		padding: 4px 8px;
		border-radius: var(--r-sm);
	}
	.x:hover {
		background: var(--fill-hover);
	}
	input {
		height: 36px;
		padding: 0 12px;
		border-radius: var(--r-md);
		background: var(--raised);
		border: 1px solid transparent;
		font-size: 14px;
	}
	input:focus {
		border-color: var(--accent);
	}
	.none {
		margin: 0;
		font-size: 13px;
		color: var(--dim-2);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 2px;
		max-height: 360px;
		overflow: auto;
		overscroll-behavior: contain;
	}
	li button {
		width: 100%;
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 6px 8px;
		border-radius: var(--r-md);
		text-align: left;
	}
	li button:hover {
		background: var(--fill-hover);
	}
	li button.exact {
		background: var(--credit-container);
	}
	.info {
		flex: 1;
		min-width: 0;
		display: grid;
	}
	.name {
		font-size: 14px;
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sub {
		display: flex;
		align-items: center;
		gap: 4px;
		font-size: 12px;
		color: var(--dim-2);
	}
	.amt {
		font-size: 13px;
		font-weight: 700;
	}
</style>
