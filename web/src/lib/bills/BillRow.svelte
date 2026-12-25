<script lang="ts">
	// One credit card in two short lines, as in Activity: what to pay and by when, and what the next bill
	// has so far. A tap opens every date, the limit, the notes and "Mark as paid" in place.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { slide } from 'svelte/transition';
	import { popIn, quintOut, reduced } from '#lib/motion.ts';
	import { ago } from '#lib/insights.ts';
	import { billDays, billDetails, billView, canMarkPaid, differenceText, nextBill, payLine, unreadText } from '#lib/bills.ts';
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
	const v = $derived(billView(c, M.isBillPaid(c, store.bills[c.last4]), store.today));
	const next = $derived(nextBill(c));
	const line = $derived(payLine(c, v));
	const flag = $derived(differenceText(c) ? 'does not add up to the bank' : unreadText(c) ? 'a newer bill is not read yet' : '');
	const marked = $derived(!!store.bills[c.last4]?.markedPaid);
	// In the row already.
	const SAID = new Set(['Status', 'New spend this cycle', 'Left to pay', 'In credit']);
	const facts = $derived([...billDays(c), ...billDetails(c, store.creditPools)].filter((r) => !SAID.has(r.k)));
	let open = $state(false);
</script>

{#snippet main()}
	<span class="logo">{#if c.network}<NetworkMark network={c.network} size={14} />{:else}<BankMark bank={c.bank} size={14} />{/if}</span>
	<span class="txt">
		<b>{c.bank} ••{c.last4}</b>
		<span class="sub" class:debit={v.rightUrgent}>{#each line as p, i (i)}{#if i}{' · '}{/if}<span class="w"><Money text={p} /></span>{/each}</span>
		{#if next && !wide}<span class="sub next"><span class="w">next bill <span class="num">{next.text}</span></span>{#if next.closes}{' · '}<span class="w">{next.closes}</span>{/if}</span>{/if}
		{#if flag}<span class="sub flag">{flag}</span>{/if}
	</span>
	{#if wide}<span class="nx">{#if next}<span class="num next">{next.text}</span>{#if next.closes}<span class="sub">{next.closes}</span>{/if}{/if}</span>{/if}
	<span class="right">
		<span class="num amt" style="color: {TONE[v.bill.tone] ?? 'var(--fg)'}">{v.bill.text}</span>
		{#key v.pill}<span class="pill" in:popIn={{ duration: 280 }} style="--t: {TONE[v.pillTone] ?? 'var(--dim-1)'}">{v.pill.toLowerCase()}</span>{/key}
	</span>
	{#if wide && !link}<span class="chev" class:up={open}><Icon name="down" size={16} /></span>{/if}
{/snippet}

<li>
	{#if link}<a class="main" class:wide href="/bills">{@render main()}</a>
	{:else}
		<button type="button" class="main" class:wide aria-expanded={open} onclick={() => (open = !open)}>{@render main()}</button>
		{#if open}
			<div class="more" transition:slide={{ duration: reduced() ? 0 : 200, easing: quintOut }}>
				<CardNotes card={c} />
				<dl class:two={wide}>
					{#each facts as r (r.k)}<div><dt>{r.k}</dt><dd><Money text={r.v} /></dd></div>{/each}
					{#if c.p2?.fetchedAt}<div><dt>Last fetched</dt><dd>{ago(c.p2.fetchedAt, store.now)}</dd></div>{/if}
				</dl>
				<div class="acts">
					{#if canMarkPaid(c, store.bills[c.last4])}<Button small kind={marked ? 'quiet' : 'tonal'} icon={marked ? 'undo' : 'check'} disabled={store.offline} onclick={() => store.setBillPaid(c.last4, !marked)}>{marked ? 'Mark as unpaid' : 'Mark as paid'}</Button>{/if}
					<CardDays card={c} label={c.billingDay ? 'Change bill days' : 'Set bill days'} />
				</div>
			</div>
		{/if}
	{/if}
</li>

<style>
	li { list-style: none; min-width: 0; }
	.main { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 56px; padding: 7px 10px; border-radius: var(--r-lg); color: var(--fg); text-align: left; text-decoration: none; transition: background-color 120ms var(--ease); }
	.main:active { background: var(--fill-pressed); }
	@media (hover: hover) { .main:hover { background: var(--fill-hover); } }
	.logo { flex: none; display: grid; place-items: center; width: 36px; height: 36px; border-radius: var(--r-md); background: var(--chip); }
	.txt { flex: 1; min-width: 0; display: grid; gap: 1px; }
	b { font-size: 14.5px; font-weight: 600; line-height: 20px; }
	.sub { color: var(--dim-1); font-size: 13px; line-height: 18px; }
	.sub.debit { color: var(--debit); }
	/* Each fact stays whole on its line; one that is wider than the line wraps in itself. */
	.w { display: inline-block; max-width: 100%; }
	.next, .flag { color: var(--pending); }
	.right { flex: none; display: grid; justify-items: end; gap: 3px; }
	.amt { font-size: 15px; font-weight: 700; white-space: nowrap; }
	.pill { padding: 1px 8px; border-radius: 999px; font-size: 11.5px; font-weight: 700; line-height: 17px; white-space: nowrap; color: var(--t); background: color-mix(in srgb, var(--t) 14%, transparent); }
	.nx { flex: 0 0 168px; display: grid; justify-items: end; gap: 1px; font-size: 14px; font-weight: 600; }
	.wide .right { flex-basis: 150px; }
	.chev { flex: none; display: grid; color: var(--dim-2); transition: rotate 200ms var(--ease-out); }
	.chev.up { rotate: 180deg; }
	.more { display: grid; gap: 10px; padding: 4px 10px 12px 56px; }
	dl { margin: 0; display: grid; gap: 5px 40px; font-size: 13.5px; line-height: 20px; }
	dl.two { grid-template-columns: repeat(2, minmax(0, 1fr)); }
	dl div { display: flex; justify-content: space-between; gap: 16px; min-width: 0; }
	dt { flex: none; color: var(--dim-2); }
	dd { margin: 0; min-width: 0; text-align: right; font-variant-numeric: tabular-nums; }
	.acts :global(button.open) { font-size: 13.5px; }
	.acts { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 16px; }
	@media (max-width: 599px) { .more { padding-left: 10px; } }
</style>
