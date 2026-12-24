<script lang="ts">
	import { slide } from 'svelte/transition';
	// Due date, limits and statement details are rarely needed: one tap shows them.
	let openDetails = $state<Record<string, boolean>>({});
	import { popIn } from '#lib/motion.ts';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import Money from '#lib/ui/Money.svelte';
	// Bills: one card per credit card with every detail, and the credit
	// limit pools. FEATURES §5.
	import { store, M } from '#lib/store.svelte.ts';
	import { billDays, billDetails, tidy, billView, canMarkPaid } from '#lib/bills.ts';
	import CardDays from '#lib/bills/CardDays.svelte';
	import CardNotes from '#lib/bills/CardNotes.svelte';
	import { ago } from '#lib/insights.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import RecurringList from '#lib/home/RecurringList.svelte';
	import { press } from '#lib/motion.ts';

	const rupees = (n: number) => '₹' + M.formatGrouped(n);
	const tone = (t: string) => (t === 'debit' ? 'var(--debit)' : t === 'credit' ? 'var(--credit)' : t === 'pending' ? 'var(--pending)' : 'var(--fg)');
	const limitTone = (p: number) => (p >= 50 ? 'var(--debit)' : p >= 30 ? 'var(--pending)' : 'var(--credit)');
	const total = $derived(store.creditTotal);

	// Desktop: one table, fields down the side and one column per card.
	const cols = $derived(
		store.cardList.map((c: any) => {
			const v = billView(c, M.isBillPaid(c, store.bills[c.last4]), store.today);
			const map = new Map([...billDays(c), ...billDetails(c, store.creditPools)].map((r) => [r.k, r.v]));
			if (c.p2?.fetchedAt) map.set('Last fetched', ago(c.p2.fetchedAt, store.now));
			return { c, v, map };
		})
	);
	// Fields already shown in the State, Bill and New spend rows.
	const SAME = new Set(['Status', 'New spend this cycle', 'Left to pay']);
	const noted = $derived(store.cardList.filter((c: any) => c.p2?.difference || c.p2?.unreadBillOn || (!c.billingDay && !c.dueDate)));
	const fields = $derived.by(() => {
		const order: string[] = [];
		for (const col of cols) for (const k of col.map.keys()) if (!order.includes(k) && !SAME.has(k)) order.push(k);
		return order;
	});
</script>

<main class="page" class:wide={store.wide}>
	<div class="top">
		<PageHeader title="Bills" back="" />
		<div class="figs">
			<div><span class="lbl">To pay</span><span class="num big" class:debit={store.billsDue > 0} class:credit={!store.billsUnknown && store.billsDue <= 0}>{store.billsUnknown ? '–' : store.billsDue > 0 ? rupees(store.billsDue) : 'All paid'}</span></div>
			<div><span class="lbl">This cycle</span><span class="num mid">{store.billsUnknown ? '–' : rupees(store.billsNext)}</span></div>
			{#if total.limit > 0}
				<div><span class="lbl">Credit used</span><span class="num mid" style="color: {limitTone(total.percent)}">{Math.round(total.percent)}%</span></div>
			{/if}
		</div>
	</div>

	{#if !store.snap}
		<Skeleton rows={6} height={220} />
	{:else if store.cardList.length === 0 && !store.failed.includes('cards')}
		<p class="empty">No credit cards yet. They appear after a bank fetch that reads a card.</p>
	{/if}

	{#if store.wide && cols.length > 0}
		<div class="wide-grid">
			<section class="card cmp-card">
				{#each noted as c (c.last4)}
					<div class="noted"><b>{c.bank} ••{c.last4}</b><CardNotes card={c} /></div>
				{/each}
				<table class="tbl cmp">
					<thead>
						<tr>
							<th></th>
							{#each cols as col (col.c.last4)}
								<th class="r">
									<span class="head">{#if col.c.network}<NetworkMark network={col.c.network} size={14} />{/if}<BankMark bank={col.c.bank} size={14} /><span><b>{col.c.bank} ••{col.c.last4}</b><span class="cn">{M.prettyCardName(col.c.name) || 'Credit card'}</span></span></span>
								</th>
							{/each}
						</tr>
					</thead>
					<tbody>
						<tr class="key">
							<td>State</td>
							{#each cols as col (col.c.last4)}<td class="r">{#key col.v.pill}<span class="pill" in:popIn={{ duration: 280 }} style="--t: {tone(col.v.pillTone)}">{col.v.pill.toLowerCase()}</span>{/key}</td>{/each}
						</tr>
						<tr class="key">
							<td>Bill</td>
							{#each cols as col (col.c.last4)}<td class="r num big-cell" style="color: {tone(col.v.bill.tone)}">{col.v.bill.text}</td>{/each}
						</tr>
						<tr class="key">
							<td>New spend</td>
							{#each cols as col (col.c.last4)}<td class="r num" style="color: {tone(col.v.soFar.tone)}">{col.v.soFar.text}</td>{/each}
						</tr>
						<tr>
							<td>Summary</td>
							{#each cols as col (col.c.last4)}<td class="r wrap" class:debit={col.v.rightUrgent}><Money text={tidy(col.v.line2)} /></td>{/each}
						</tr>
						{#each fields as k (k)}
							<tr>
								<td>{k}</td>
								{#each cols as col (col.c.last4)}<td class="r wrap"><Money text={col.map.get(k) ?? '–'} /></td>{/each}
							</tr>
						{/each}
						<tr>
							<td>Bill days</td>
							{#each cols as col (col.c.last4)}<td class="r"><CardDays card={col.c} label={col.c.billingDay ? 'Change' : 'Set'} /></td>{/each}
						</tr>
						<tr>
							<td></td>
							{#each cols as col (col.c.last4)}
								<td class="r">
									{#if canMarkPaid(col.c, store.bills[col.c.last4])}
										<button class="btn small" use:press onclick={() => store.setBillPaid(col.c.last4, !store.bills[col.c.last4]?.markedPaid)}>
											{store.bills[col.c.last4]?.markedPaid ? 'Mark unpaid' : 'Mark paid'}
										</button>
									{/if}
								</td>
							{/each}
						</tr>
					</tbody>
				</table>
			</section>
			{#if total.limit > 0}
				<section class="card pools">
					<h2 class="card-title">Credit limits</h2>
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
				</section>
			{/if}
		</div>
	{:else}
	<div class="grid">
		{#each store.cardList as c, ci (c.last4)}
			{@const paid = M.isBillPaid(c, store.bills[c.last4])}
			{@const v = billView(c, paid, store.today)}
			{@const network = M.cardNetwork({ accountType: 'credit', last4: c.last4 }, store.cardOverviews)}
			<article class="card bill stagger-in" style="--i: {ci}">
				<header>
					<span class="logo"><BankMark bank={c.bank} size={18} /></span>
					<span class="name">
						<b>{c.bank} ••{c.last4}</b>
						<span class="cardname">{M.prettyCardName(c.name) || 'Credit card'} <NetworkMark {network} size={11} /></span>
					</span>
					{#key v.pill}<span class="pill" in:popIn={{ duration: 280 }} style="--t: {tone(v.pillTone)}">{v.pill}</span>{/key}
				</header>
				<div class="amounts">
					<div><span class="lbl">Bill</span><span class="num big" style="color: {tone(v.bill.tone)}">{v.bill.text}</span></div>
					<div><span class="lbl">New spend</span><span class="num mid" style="color: {tone(v.soFar.tone)}">{v.soFar.text}</span></div>
				</div>
				<p class="line2" class:debit={v.rightUrgent}><Money text={tidy(v.line2)} /></p>
				<CardNotes card={c} />
				<dl class="days">
					{#each billDays(c) as r (r.k)}
						<dt>{r.k}</dt>
						<dd>{r.v}</dd>
					{/each}
				</dl>
				<button class="more" aria-expanded={!!openDetails[c.last4]} onclick={() => (openDetails[c.last4] = !openDetails[c.last4])}>
					{openDetails[c.last4] ? 'Hide details' : 'Details'}
				</button>
				{#if openDetails[c.last4]}
					<dl transition:slide={{ duration: 220 }}>
						{#each billDetails(c, store.creditPools) as r (r.k)}
							<dt>{r.k}</dt>
							<dd><Money text={r.v} /></dd>
						{/each}
						{#if c.p2?.fetchedAt}<dt>Last fetched</dt><dd>{ago(c.p2.fetchedAt, store.now)}</dd>{/if}
						<dt>Bill days</dt><dd><CardDays card={c} label="Change" /></dd>
					</dl>
				{/if}
				{#if canMarkPaid(c, store.bills[c.last4])}
					<button class="btn" onclick={() => store.setBillPaid(c.last4, !store.bills[c.last4]?.markedPaid)}>
						{store.bills[c.last4]?.markedPaid ? 'Mark as unpaid' : 'Mark as paid'}
					</button>
				{/if}
			</article>
		{/each}

		{#if total.limit > 0}
			<article class="card pools">
				<h2 class="card-title">Credit limits</h2>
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
			</article>
		{/if}
	</div>
	{/if}
	<div class="rec-wrap"><RecurringList /></div>
</main>

<style>
	.noted {
		display: grid;
		gap: 6px;
		margin-bottom: 14px;
		font-size: 13px;
	}
	dl.days {
		margin: 12px 0 4px;
	}
	.more {
		background: none;
		border: 0;
		min-height: 44px;
		padding: 4px 12px 4px 0;
		color: var(--muted);
		font: inherit;
		font-size: 0.8em;
		cursor: pointer;
		text-decoration: underline dotted;
		text-underline-offset: 3px;
	}
	.page {
		width: min(100%, 560px);
		margin: 0 auto;
		padding: 12px 12px 48px;
		display: grid;
		gap: 18px;
	}
	.page.wide {
		width: 100%;
		margin: 0 auto;
		max-width: var(--page-max);
		padding: 24px 28px 48px;
	}
	.top {
		display: flex;
		flex-wrap: wrap;
		align-items: flex-end;
		justify-content: space-between;
		gap: 12px 32px;
	}
	.figs {
		display: flex;
		flex-wrap: wrap;
		gap: 8px clamp(20px, 6vw, 36px);
	}
	.figs > div,
	.amounts > div {
		display: grid;
	}
	.lbl {
		font-size: 13px;
		font-weight: 600;
		color: var(--dim-2);
	}
	.big {
		font-size: 28px;
		font-weight: 700;
	}
	.mid {
		font-size: 20px;
		font-weight: 700;
	}
	.grid {
		display: grid;
		gap: 18px;
		grid-template-columns: repeat(auto-fill, minmax(min(340px, 100%), 1fr));
		align-items: start;
	}
	.bill header {
		display: flex;
		align-items: center;
		gap: 12px;
		margin-bottom: 14px;
	}
	.logo {
		width: 44px;
		height: 44px;
		border-radius: var(--r-lg);
		background: var(--raised);
		display: grid;
		place-items: center;
		flex: none;
	}
	.name {
		flex: 1;
		display: grid;
		min-width: 0;
	}
	.cardname {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 13px;
		color: var(--dim-2);
	}
	.pill {
		font-size: 12px;
		font-weight: 700;
		padding: 3px 10px;
		border-radius: var(--r-md);
		color: var(--t);
		background: color-mix(in srgb, var(--t) 16%, transparent);
		white-space: nowrap;
	}
	.amounts {
		display: flex;
		flex-wrap: wrap;
		gap: 8px 28px;
	}
	.line2 {
		margin: 8px 0 12px;
		font-size: 14px;
		color: var(--dim-1);
	}
	dl {
		margin: 0 0 14px;
		padding-top: 12px;
		border-top: 1px solid var(--sep);
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 6px 16px;
		font-size: 13px;
	}
	dt {
		color: var(--dim-2);
	}
	dd {
		margin: 0;
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.btn {
		padding: 10px 16px;
		border-radius: var(--r-lg);
		font-weight: 700;
		color: var(--accent-text);
		background: var(--accent-container);
	}
	.btn:hover {
		background: var(--chip-active-hover);
	}
	.pool {
		display: grid;
		gap: 6px;
		padding: 8px 0;
	}
	.pl {
		display: flex;
		gap: 10px;
		align-items: baseline;
		font-size: 14px;
	}
	.pl > :nth-child(2) {
		flex: 1;
		color: var(--dim-1);
	}
	.bar {
		height: 8px;
		border-radius: var(--r-xs);
		background: var(--track);
		overflow: hidden;
	}
	.bar span {
		display: block;
		height: 100%;
		border-radius: var(--r-xs);
	}
	.shared {
		margin: 0;
		font-size: 12px;
		color: var(--dim-3);
	}
	.empty {
		color: var(--dim-2);
	}
	.wide-grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 320px;
		gap: var(--s-3);
		align-items: start;
	}
	@media (max-width: 1240px) {
		.wide-grid { grid-template-columns: minmax(0, 1fr); }
		.wide-grid .pools { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 0 32px; }
		.wide-grid .pools h2 { grid-column: 1 / -1; }
	}
	/* The names of the rows stay when many cards make the table scroll. */
	.cmp tr > :first-child { position: sticky; left: 0; z-index: 1; background: var(--surface); }
	.cmp-card {
		overflow-x: auto;
	}
	.cmp th {
		height: auto;
		padding-top: 4px;
		padding-bottom: 8px;
		vertical-align: bottom;
	}
	.head {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		text-align: left;
		color: var(--fg);
		font-size: 13px;
	}
	.head > span {
		display: grid;
	}
	.cn {
		font-size: 11px;
		color: var(--dim-3);
		font-weight: 500;
	}
	.cmp td:first-child {
		color: var(--dim-2);
		font-size: 12px;
	}
	.cmp tr.key td {
		height: 38px;
	}
	.big-cell {
		font-size: 18px;
		font-weight: 700;
	}
	.cmp .wrap {
		white-space: normal;
		font-size: 12px;
	}
	.btn.small {
		padding: 6px 12px;
		font-size: 12px;
		min-height: 30px;
	}
	.rec-wrap { margin-top: 16px; }
</style>
