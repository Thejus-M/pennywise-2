<script lang="ts">
	// Bills: what to pay now, what the next bills have so far, one row for each credit card, the credit
	// limits, and the payments that come back. The details of a card open on a tap (BillRow).
	import { store, M } from '#lib/store.svelte.ts';
	import BillRow from '#lib/bills/BillRow.svelte';
	import Limits from '#lib/bills/Limits.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';

	const rupees = (n: number) => '₹' + M.formatGrouped(n);
	const known = $derived(!store.billsUnknown && store.cardList.length > 0);
</script>

<main class="pw-page page" class:wide={store.wide}>
	<PageHeader title="Bills" back="" />
	{#if known}
		<div class="box figs">
			<div><span class="lbl">To pay now</span><span class="num big" class:debit={store.billsDue > 0} class:credit={store.billsDue <= 0}>{store.billsDue > 0 ? rupees(store.billsDue) : 'All paid'}</span></div>
			<div><span class="lbl">In the next bills</span><span class="num big" class:next={store.billsNext > 0}>{rupees(store.billsNext)}</span></div>
		</div>
	{/if}

	{#if !store.snap}
		<Skeleton rows={6} height={220} />
	{:else if store.cardList.length === 0 && store.failed.includes('cards')}
		<EmptyState error title="Your cards did not load" text="They are safe on the server."><Button onclick={() => store.refresh()}>Try again</Button></EmptyState>
	{:else if store.cardList.length === 0}
		<EmptyState title="No credit cards yet" text="A card shows here after a bank fetch that reads it."><Button href="/accounts">Go to Accounts</Button></EmptyState>
	{:else}
		<div class="cols">
			<section aria-labelledby="b-cards" id="cards">
				<h2 id="b-cards">Credit cards</h2>
				<div class="box">
				{#if store.wide}<div class="heads" aria-hidden="true"><span>Card</span><span class="n">Next bill</span><span class="p">To pay now</span></div>{/if}
				<ul>{#each store.cardList as c (c.accountId)}<BillRow card={c} wide={store.wide} />{/each}</ul>
				</div>
			</section>
			<section aria-labelledby="b-limits" id="limits">
				<h2 id="b-limits">Credit limits</h2>
				<div class="box pools"><Limits /></div>
			</section>
		</div>
	{/if}
	<a class="to-rec" href="/recurring">
		<Icon name="repeat" size={18} />
		<span>Recurring payments</span>
		{#if store.recurringLate > 0}<span class="late">{store.recurringLate} late</span>{/if}
		<Icon name="right" size={16} />
	</a>
</main>

<style>
	/* One standard for the whole page: a title on the page, then one box. Every box has the same
	   width, corners and inner edge; Recurring below follows it. */
	.box { padding: 4px; border-radius: var(--r-xl); background: var(--surface); }
	h2 { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 44px; margin: 0; padding: 0 14px 0 2px; font-size: 15px; font-weight: 700; }
	.figs { display: grid; grid-template-columns: 1fr 1fr; }
	.figs > div { display: grid; gap: 2px; min-width: 0; padding: 10px; }
	.figs > div + div { box-shadow: -1px 0 0 var(--sep); padding-left: 14px; }
	.lbl { color: var(--dim-2); font-size: 13px; font-weight: 600; }
	.big { font-size: clamp(17px, 5vw, 26px); font-weight: 700; line-height: 1.25; }
	.next { color: var(--pending); }
	.cols { display: grid; gap: 16px; align-items: start; grid-template-columns: minmax(0, 1fr); }
	@media (min-width: 1100px) { .cols { grid-template-columns: minmax(0, 1fr) 320px; } }
	ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: minmax(0, 1fr); }
	.heads { display: flex; gap: 10px; padding: 8px 38px 4px 64px; color: var(--dim-2); font-size: 12px; font-weight: 600; }
	.heads > :first-child { flex: 1; }
	.heads .n, .heads .p { text-align: right; }
	.heads .n { flex: 0 0 168px; }
	.heads .p { flex: 0 0 150px; }
	.pools { padding: 4px 14px; }
	.to-rec { display: flex; align-items: center; gap: 10px; min-height: 52px; margin-top: 16px; padding: 0 14px; border-radius: var(--r-xl); background: var(--surface); color: var(--fg); font-weight: 600; text-decoration: none; }
	.to-rec span:first-of-type { flex: 1; }
	.to-rec .late { flex: none; color: var(--pending); font-size: 13px; }
	.to-rec:hover { background: var(--chip-hover); }
</style>
