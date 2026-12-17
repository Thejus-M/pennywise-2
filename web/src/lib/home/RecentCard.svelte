<script lang="ts">
	// Newest rows across every bank, or only the ones to review. A tick marks
	// a row reviewed in place; a click opens it in Transactions.
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { press, replay, glide } from '#lib/motion.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';
	import Icon from '#lib/ui/Icon.svelte';

	let { count = 12 }: { count?: number } = $props();
	let tab = $state<'all' | 'review'>(store.toReview > 0 ? 'review' : 'all');
	const rows = $derived(
		(tab === 'review' ? store.transactions.filter((t: any) => !t.tracked && !t.accountClosed) : store.transactions).slice(0, count)
	);
	function open(id: string) {
		if (tab === 'review') store.showReview();
		else store.clearFilters();
		store.openId = id;
		goto('/transactions');
	}
	function tick(e: MouseEvent, t: any) {
		e.stopPropagation();
		replay((e.currentTarget as HTMLElement).closest('tr'), 'flash');
		replay(e.currentTarget as HTMLElement, 'pop');
		store.setReviewed([t.id], !t.tracked);
	}
</script>

<section class="card" aria-labelledby="rec-title">
	<h2 class="card-title" id="rec-title">
		<span class="tabs" role="tablist" use:glide={{ active: 'button.on', bg: 'var(--fill-selected)', radius: '8px' }}>
			<button role="tab" aria-selected={tab === 'all'} class:on={tab === 'all'} use:press onclick={() => (tab = 'all')}>Recent</button>
			<button role="tab" aria-selected={tab === 'review'} class:on={tab === 'review'} use:press onclick={() => (tab = 'review')}>
				To review{#if store.toReview > 0}<span class="count">{store.toReview}</span>{/if}
			</button>
		</span>
		{#if tab === 'review' && store.toReview > 0}
			<a href="/transactions" title="R" onclick={() => store.startReview()}>Start review</a>
		{:else}
			<a href="/transactions" onclick={() => (tab === 'review' ? store.showReview() : store.clearFilters())}>All</a>
		{/if}
	</h2>
	{#if rows.length === 0}
		<p class="empty">{tab === 'review' ? 'Nothing to review. Every row is checked.' : 'No transactions yet.'}</p>
	{:else}
		<table class="tbl">
			<thead><tr><th>Date</th><th>Name</th><th>Category</th><th>Account</th><th class="r">Amount</th><th></th></tr></thead>
			<tbody>
				{#each rows as t (t.id)}
					{@const leg = !!(t.transferId || t.transferSelf)}
					{@const network = M.cardNetwork(t, store.cardOverviews)}
					<tr class="click" class:arrive={store.fresh.has(t.id)} onclick={() => open(t.id)}>
						<td class="sub">{M.formatDate(t.date)}</td>
						<td class="grow"><span class="nm"><CatAvatar category={leg ? '' : t.category} sub={t.subcategory} amount={t.amount} transfer={leg} size={22} /><span class="text">{M.transactionDisplayName(t, store.merchantNames)}</span></span></td>
						<td class="sub cat">{leg ? 'Transfer' : t.category || '–'}</td>
						<td class="sub"><span class="acct">{#if network}<NetworkMark {network} size={10} />{/if}<BankMark bank={t.bank} size={10} />••{t.last4}</span></td>
						<td class="r num b" class:debit={!leg && t.amount < 0} class:credit={!leg && t.amount > 0}>{M.formatAmount(t)}</td>
						<td class="r">
							<button class="tick hit" class:on={t.tracked} disabled={store.cashewTracks} title={store.cashewTracks ? (t.tracked ? 'In Cashew' : 'Not in Cashew yet') : t.tracked ? 'Reviewed. Click to undo.' : 'Mark reviewed'} aria-label={t.tracked ? 'Reviewed' : 'Mark reviewed'} aria-pressed={t.tracked} onclick={(e) => tick(e, t)}>
								<Icon name="check" size={14} />
							</button>
						</td>
					</tr>
				{/each}
			</tbody>
		</table>
	{/if}
</section>

<style>
	.nm {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}
	.text {
		overflow: hidden;
		text-overflow: ellipsis;
		font-weight: 600;
	}
	.cat {
		max-width: 140px;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.acct {
		display: inline-flex;
		align-items: center;
		gap: 4px;
	}
	.sub {
		color: var(--dim-2);
		font-size: 12px;
	}
	.tick {
		width: 24px;
		height: 24px;
		border-radius: var(--r-sm);
		display: inline-grid;
		place-items: center;
		color: var(--dim-4);
		border: 1.5px solid var(--border-normal);
		vertical-align: middle;
	}
	.tick:hover {
		color: var(--credit);
		border-color: var(--credit);
	}
	.tick.on {
		border-color: transparent;
		color: var(--credit);
	}
	.tick.on:hover {
		color: var(--dim-2);
	}
	.empty {
		margin: 4px 0;
		font-size: 13px;
		color: var(--dim-2);
	}
</style>
