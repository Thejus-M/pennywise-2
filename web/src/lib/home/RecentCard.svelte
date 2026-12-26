<script lang="ts">
	import { openTransaction } from '#lib/open.ts';
	import Segment from '#lib/ui/Segment.svelte';
	// Newest rows across every bank, or only the ones to review. A tick marks
	// a row reviewed in place; a click opens it in Transactions.
	import { store, M } from '#lib/store.svelte.ts';
	import { replay } from '#lib/motion.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import AccountMark from '#lib/ui/AccountMark.svelte';
	import Icon from '#lib/ui/Icon.svelte';

	let { count = 12 }: { count?: number } = $props();
	let tab = $state<'all' | 'review'>(store.toReview > 0 ? 'review' : 'all');
	const all = $derived(tab === 'review' ? store.transactions.filter((t: any) => !t.tracked && !t.accountClosed && !t.fuelReturn) : store.transactions);
	const rows = $derived(all.slice(0, count));
	/** A column with nothing in it takes no room. */
	const cats = $derived(rows.some((t: any) => t.transferId || t.transferSelf || t.category));
	function open(id: string) {
		if (tab === 'review') store.showReview();
		else store.clearFilters();
		openTransaction(id);
	}
	function tick(e: MouseEvent, t: any) {
		e.stopPropagation();
		replay((e.currentTarget as HTMLElement).closest('tr'), 'flash');
		replay(e.currentTarget as HTMLElement, 'pop');
		void store.toggleReviewed(t);
	}
</script>

<section class="card" aria-labelledby="rec-title">
	<h2 class="card-title" id="rec-title">
		<Segment title tabs label="Recent payments or the ones to review" value={tab} onpick={(v) => (tab = v)} options={[{ id: 'all', label: 'Recent' }, { id: 'review', label: 'To review', count: store.toReview }]} />
		{#if tab === 'review' && store.toReview > 0}
			<a href="/transactions" title="R" onclick={() => store.startReview()}>Start review</a>
		{:else}
			<a href="/transactions" onclick={() => (tab === 'review' ? store.showReview() : store.clearFilters())}>All</a>
		{/if}
	</h2>
	{#if rows.length === 0}
		<p class="empty">{tab === 'review' ? 'Nothing to review. Every payment is checked.' : 'No payments yet.'}</p>
	{:else}
		<table class="tbl">
			<thead><tr><th>Date</th><th>Name</th>{#if cats}<th>Category</th>{/if}<th>Account</th><th class="r">Amount</th><th></th></tr></thead>
			<tbody>
				{#each rows as t (t.id)}
					{@const leg = !!(t.transferId || t.transferSelf)}
					{@const network = M.cardNetwork(t, store.cardOverviews)}
					<tr class="click" class:arrive={store.fresh.has(t.id)} onclick={() => open(t.id)}>
						<td class="sub">{M.formatDate(t.date)}</td>
						<td class="grow"><span class="nm"><CatAvatar category={leg ? '' : t.category} sub={t.subcategory} amount={t.amount} transfer={leg} size={22} /><button class="text" onclick={(e) => { e.stopPropagation(); open(t.id); }}>{M.transactionDisplayName(t, store.merchantNames)}</button></span></td>
						{#if cats}<td class="sub cat">{leg ? 'Transfer' : t.category || ''}</td>{/if}
						<td class="sub"><span class="acct"><AccountMark card={t.accountType === 'credit'} bank={t.bank} last4={t.last4} {network} /></span></td>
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
		{#if tab === 'review' && all.length > rows.length}<a class="more" href="/transactions" onclick={() => store.showReview()}>See all {all.length}</a>{/if}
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
		padding: 0;
		color: inherit;
		font-size: inherit;
		text-align: left;
		white-space: nowrap;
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
	@media (hover: hover) { .tick:hover {
		color: var(--credit);
		border-color: var(--credit);
	} }
	.tick.on {
		border-color: transparent;
		color: var(--credit);
	}
	@media (hover: hover) { .tick.on:hover {
		color: var(--dim-2);
	} }
	.more { display: block; padding: 12px 0 2px; font-size: 13px; font-weight: 600; }
	.empty {
		margin: 4px 0;
		font-size: 13px;
		color: var(--dim-2);
	}
</style>
