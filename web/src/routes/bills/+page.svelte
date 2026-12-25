<script lang="ts">
	// Bills: what to pay now, what the next bills have so far, one row for each credit card, the credit
	// limits, and the payments that come back. The details of a card open on a tap (BillRow).
	import { store, M } from '#lib/store.svelte.ts';
	import BillRow from '#lib/bills/BillRow.svelte';
	import RecurringCard from '#lib/recurring/RecurringCard.svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';

	const rupees = (n: number) => '₹' + M.formatGrouped(n);
	const limitTone = (p: number) => (p >= 50 ? 'var(--debit)' : p >= 30 ? 'var(--pending)' : 'var(--credit)');
	const total = $derived(store.creditTotal);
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
		<div class="cols" class:lone={!(total.limit > 0)}>
			<section aria-labelledby="b-cards">
				<h2 id="b-cards">Credit cards</h2>
				<div class="box">
				{#if store.wide}<div class="heads" aria-hidden="true"><span>Card</span><span class="n">Next bill</span><span class="p">To pay now</span></div>{/if}
				<ul>{#each store.cardList as c (c.last4)}<BillRow card={c} wide={store.wide} />{/each}</ul>
				</div>
			</section>
			{#if total.limit > 0}
				<section aria-labelledby="b-limits">
					<h2 id="b-limits">Credit limits <span class="num" style="color: {limitTone(total.percent)}">{Math.round(total.percent)}% used</span></h2>
					<div class="box pools">
					{#each total.pools ?? [] as p (p.label)}
						<div class="pool">
							<div class="pl">
								<b>{p.label}</b>
								{#if p.credit > 0}
									<span class="credit">{rupees(p.credit)} in credit</span>
								{:else}
									<span><span class="num">{rupees(p.used)}</span> of <span class="num">{rupees(p.limit)}</span></span>
									<b style="color: {limitTone(p.percent)}">{Math.round(p.percent)}%</b>
								{/if}
							</div>
							<div class="bar"><span class="grow-x" style="width: max(2px, {Math.min(100, p.percent)}%); background: {limitTone(p.percent)}"></span></div>
							{#if p.cards > 1}<p class="shared">One limit shared by {p.cards} cards</p>{/if}
						</div>
					{/each}
					</div>
				</section>
			{/if}
		</div>
	{/if}
	<RecurringCard />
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
	@media (min-width: 1100px) { .cols:not(.lone) { grid-template-columns: minmax(0, 1fr) 320px; } }
	ul { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: minmax(0, 1fr); }
	.heads { display: flex; gap: 10px; padding: 8px 38px 4px 64px; color: var(--dim-2); font-size: 12px; font-weight: 600; }
	.heads > :first-child { flex: 1; }
	.heads .n, .heads .p { text-align: right; }
	.heads .n { flex: 0 0 168px; }
	.heads .p { flex: 0 0 150px; }
	.pools { padding: 8px 14px; }
	.pool { display: grid; gap: 6px; padding: 7px 0; }
	.pl { display: flex; align-items: baseline; gap: 10px; font-size: 13.5px; }
	.pl > :nth-child(2) { flex: 1; color: var(--dim-1); }
	.bar { height: 6px; border-radius: 999px; background: var(--track); overflow: hidden; }
	.bar span { display: block; height: 100%; border-radius: 999px; }
	.shared { margin: 0; color: var(--dim-2); font-size: 12px; }
</style>
