<script lang="ts">
	// Every card bill in one table: due date, bill, this cycle so far, state.
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { tidy, billView, differenceText } from '#lib/bills.ts';
	import { creditTone } from '#lib/insights.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';

	const r = (n: number) => '₹' + M.formatGrouped(n);
	const tone = (t: string) => (t === 'debit' ? 'var(--debit)' : t === 'credit' ? 'var(--credit)' : t === 'pending' ? 'var(--pending)' : 'var(--fg)');
	const total = $derived(store.creditTotal);
	const differ = $derived(store.cardList.filter((c: any) => differenceText(c)));
	const days = (iso: string) => (iso ? M.daysUntil(iso) : null);
</script>

<section class="card" aria-labelledby="bills-title">
	<h2 class="card-title" id="bills-title">
		<span>Bills <span class="sub">· <span class="num">{store.billsUnknown ? '–' : r(store.billsDue)}</span> to pay{#if store.billsNext >= 0.005} · <span class="num next">{r(store.billsNext)}</span> in the next bills{/if}</span></span>
		<a class="hit" href="/bills">Details</a>
	</h2>
	{#if !store.cardList.length}
		<p class="empty">{store.billsUnknown ? 'The cards did not load.' : 'No credit card yet. Bills show here after a bank with a card is added.'} {#if !store.billsUnknown}<a href="/settings/banks">Add a bank</a>{/if}</p>
	{:else}
	<table class="tbl">
		<thead>
			<tr><th>Card</th><th>Due</th><th class="r">Bill</th><th class="r">Next bill</th><th class="r">State</th></tr>
		</thead>
		<tbody>
			{#each store.cardList as c (c.last4)}
				{@const v = billView(c, M.isBillPaid(c, store.bills[c.last4]), store.today)}
				{@const d = days(c.dueDate)}
				<tr class="click" onclick={() => goto('/bills')} title={tidy(v.line2)}>
					<td><span class="card-cell">{#if c.network}<NetworkMark network={c.network} size={12} />{:else}<BankMark bank={c.bank} size={12} />{/if}<a class="name" href="/bills" onclick={(e) => e.stopPropagation()}>{String(c.bank).toUpperCase()} <span class="sub">••{c.last4}</span></a></span></td>
					<td class:debit={d !== null && d <= 3 && v.pillTone === 'debit'}>{#if v.pillTone !== 'debit' && !v.partPaid && c.p2?.cycleTo}<span class="sub">next bill {M.formatDate(c.p2.cycleTo)}</span>{:else}{c.dueDate ? M.formatDate(c.dueDate) : '–'}{#if d !== null && d >= 0}<span class="sub gap">· {d}d</span>{/if}{/if}</td>
					<td class="r num" style="color: {tone(v.bill.tone)}">{v.bill.text}</td>
					<td class="r num sub">{v.soFar.text}</td>
					<td class="r"><span class="pill" style="--t: {tone(v.pillTone)}">{v.pill.toLowerCase()}</span></td>
				</tr>
			{/each}
		</tbody>
	</table>
	{/if}
	{#each differ as c (c.last4)}
		<p class="differs"><a href="/bills">{c.bank} ••{c.last4}: the payments do not add up to the bank's figure</a></p>
	{/each}
	{#if total.limit > 0}
		<div class="limit">
			<span>Credit used <span class="num">{r(total.used)}</span> of <span class="num">{r(total.limit)}</span></span>
			<span class="bar-cell"><span style="width: max(2px, {Math.min(100, total.percent)}%); background: {creditTone(total.percent)}"></span></span>
			<b>{Math.round(total.percent)}%</b>
		</div>
	{/if}
</section>

<style>
	.card-cell {
		display: inline-flex;
		align-items: center;
		gap: 6px;
	}
	.pill {
		font-size: 11px;
		font-weight: 700;
		padding: 2px 7px;
		border-radius: var(--r-sm);
		color: var(--t);
		background: color-mix(in srgb, var(--t) 15%, transparent);
	}
	.name { color: inherit; text-decoration: none; }
	.limit {
		display: grid;
		grid-template-columns: auto 1fr auto;
		align-items: center;
		gap: 10px;
		margin-top: 10px;
		font-size: 12px;
		color: var(--dim-2);
	}
	.differs {
		margin: 8px 0 0;
		font-size: 12px;
	}
	.differs a {
		color: var(--pending);
	}
	.sub {
		color: var(--dim-2);
		font-weight: 500;
	}
	.next { color: var(--pending); }
	.gap {
		margin-left: 4px;
	}
</style>
