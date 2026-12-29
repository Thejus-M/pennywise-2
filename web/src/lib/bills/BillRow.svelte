<script lang="ts">
	// One credit card, always two lines of one height: the card and what to pay; how the bill stands and
	// what the next one has so far. A tap opens every date, the limit, the notes and "Mark as paid" in place.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { slide } from 'svelte/transition';
	import { quintOut, reduced } from '#lib/motion.ts';
	import { ago } from '#lib/insights.ts';
	import { billDays, billDetails, billView, canMarkPaid, differenceText, nextBill, paymentNotes, payLine, rowLine, unreadText } from '#lib/bills.ts';
	import { store, M } from '#lib/store.svelte.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import Button from '#lib/ui/Button.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Money from '#lib/ui/Money.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';
	import CardDays from './CardDays.svelte';
	import CardNotes from './CardNotes.svelte';

	let { card: c, link = false, wide = false }: { card: any; /** On Home: a tap goes to the Bills page. */ link?: boolean; /** Room for the figures side by side. */ wide?: boolean } = $props();
	const TONE: Record<string, string> = { debit: 'var(--debit)', credit: 'var(--credit)', pending: 'var(--pending)' };
	const v = $derived(billView(c, M.isBillPaid(c, store.bills[c.accountId]), store.today));
	const next = $derived(nextBill(c));
	const line = $derived(rowLine(c, v));
	const tone = $derived(TONE[v.bill.tone] ?? 'var(--fg)');
	const amount = $derived(v.bill.text.replace(/ credit$/, ''));
	/** "₹3.00 of ₹1,200.00 paid" on a part-paid bill. */
	const partly = $derived(payLine(c, v).find((x) => / of ₹.* paid$/.test(x)) ?? '');
	const flag = $derived(differenceText(c) ? `the payments differ from ${c.bank}` : unreadText(c) ? 'a newer bill is not read yet' : paymentNotes(c).length ? 'a payment to check' : '');
	const marked = $derived(!!store.bills[c.accountId]?.markedPaid);
	// In the row already.
	const SAID = new Set(['Status', 'New spend this cycle', 'Left to pay', 'In credit']);
	const facts = $derived([...billDays(c), ...billDetails(c, store.creditPools)].filter((r) => !SAID.has(r.k)));
	let open = $state(false);
</script>

{#snippet main()}
	<span class="logo">{#if c.network}<NetworkMark network={c.network} size={16} />{:else}<BankMark bank={c.bank} size={16} />{/if}</span>
	<span class="txt">
		<span class="l">
			<b>{String(c.bank).toUpperCase()} ••{c.last4}</b>
			{#if flag}<span class="flag" role="img" aria-label={flag} title={flag}><Icon name="warning" size={14} /></span>{/if}
			{#if !wide}<span class="num amt" style="color: {tone}">{amount}</span>{/if}
		</span>
		<span class="l sub"><span class="how" class:debit={v.rightUrgent}><Money text={line} /></span>{#if next && !wide}<span class="next">next <span class="num">{next.text}</span></span>{/if}</span>
	</span>
	{#if wide}
		<span class="nx">{#if next}<span class="num next">{next.text}</span>{#if next.closes}<span class="sub">{next.closes}</span>{/if}{/if}</span>
		<span class="num amt" style="color: {tone}">{amount}</span>
		{#if !link}<span class="chev" class:up={open}><Icon name="down" size={16} /></span>{/if}
	{/if}
{/snippet}

<li>
	{#if link}<a class="main" class:wide href="/bills">{@render main()}</a>
	{:else}
		<button type="button" class="main" class:wide aria-expanded={open} onclick={() => (open = !open)}>{@render main()}</button>
		{#if open}
			<div class="more" transition:slide={{ duration: reduced() ? 0 : 200, easing: quintOut }}>
				<CardNotes card={c} />
				{#if partly}<p><Money text={partly} /></p>{/if}
				<dl class:two={wide}>
					{#each facts as r (r.k)}<div><dt>{r.k}</dt><dd><Money text={r.v} /></dd></div>{/each}
					{#if c.p2?.fetchedAt}<div><dt>Last fetched</dt><dd>{ago(c.p2.fetchedAt, store.now)}</dd></div>{/if}
				</dl>
				<div class="acts">
					{#if canMarkPaid(c, store.bills[c.accountId])}<Button small kind={marked ? 'quiet' : 'tonal'} icon={marked ? 'undo' : 'check'} disabled={store.offline} onclick={() => store.setBillPaid(c.accountId, !marked)}>{marked ? 'Mark as unpaid' : 'Mark as paid'}</Button>{/if}
					<CardDays card={c} label={c.billingDay ? 'Change bill days' : 'Set bill days'} />
				</div>
			</div>
		{/if}
	{/if}
</li>

<style>
	li { list-style: none; min-width: 0; }
	.main { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 68px; padding: 11px 10px; border-radius: var(--r-lg); color: var(--fg); text-align: left; text-decoration: none; transition: background-color 120ms var(--ease); }
	.main:active { background: var(--fill-pressed); }
	@media (hover: hover) { .main:hover { background: var(--fill-hover); } }
	.logo { flex: none; display: grid; place-items: center; width: 42px; height: 42px; border-radius: var(--r-md); background: var(--chip); }
	.txt { flex: 1; min-width: 0; display: grid; gap: 3px; }
	.l { display: flex; align-items: center; gap: 6px; min-width: 0; }
	b { font-size: 15.5px; font-weight: 600; line-height: 21px; white-space: nowrap; }
	.sub { color: var(--dim-1); font-size: 13px; line-height: 18px; }
	.how { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.how.debit { color: var(--debit); }
	.next, .flag { flex: none; color: var(--pending); }
	.flag { display: grid; }
	.amt { margin-left: auto; font-size: 16px; font-weight: 700; line-height: 21px; white-space: nowrap; }
	.nx { flex: 0 0 168px; display: grid; justify-items: end; gap: 1px; font-size: 14px; font-weight: 600; }
	.wide > .amt { flex: 0 0 150px; margin: 0; text-align: right; }
	.more p { margin: 0; font-size: 13.5px; }
	.chev { flex: none; display: grid; color: var(--dim-2); transition: rotate 200ms var(--ease-out); }
	.chev.up { rotate: 180deg; }
	.more { display: grid; gap: 10px; padding: 4px 10px 12px 64px; }
	dl { margin: 0; display: grid; gap: 5px 40px; font-size: 13.5px; line-height: 20px; }
	dl.two { grid-template-columns: repeat(2, minmax(0, 1fr)); }
	dl div { display: flex; justify-content: space-between; gap: 16px; min-width: 0; }
	dt { flex: none; color: var(--dim-2); }
	dd { margin: 0; min-width: 0; text-align: right; font-variant-numeric: tabular-nums; }
	.acts :global(button.open) { font-size: 13.5px; }
	.acts { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; }
	@media (max-width: 599px) { .more { padding-left: 10px; } }
</style>
