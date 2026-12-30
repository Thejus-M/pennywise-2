<script lang="ts">
	// Every payment that comes back: late, coming up, done and ended. A row opens to its last payments and
	// to Change, It ended and Remove. "Add" shows the payees that come back by themselves.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import { slide } from 'svelte/transition';
	import { quintOut, reduced } from '#lib/motion.ts';
	import Button from '#lib/ui/Button.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { openTransaction } from '#lib/open.ts';
	import RecurringForm from './RecurringForm.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import { everyWord, groupOf, monthly, shortState, stateLine, type Group } from './words.ts';

	const all = $derived<any[]>(store.snap?.recurring ?? []);
	const found = $derived<any[]>(store.snap?.recurringFound ?? []);
	const often = $derived(found.filter((g) => g.cadence !== 'weekly'));
	const weekly = $derived(found.filter((g) => g.cadence === 'weekly'));
	const ordered = $derived<any[]>(M.recurringOrder(all, true));
	const groups = $derived(([['late', 'Late'], ['soon', 'Coming up'], ['done', 'Done this time'], ['ended', 'Ended']] as [Group, string][]).map(([id, title]) => ({ id, title, rows: ordered.filter((s) => groupOf(s) === id) })).filter((g) => g.rows.length));
	const perMonth = $derived(monthly(all));
	const rs = (n: number) => '₹' + M.formatGrouped(n);
	const dur = () => ({ duration: reduced() ? 0 : 220, easing: quintOut });

	let openId = $state('');
	let allHits = $state<Record<string, boolean>>({});
	let showEnded = $state(false);
	let adding = $state(false);
	let edit = $state<any>(null);
	let track = $state<any>(null);
	let el = $state<HTMLElement>();
	// "Recurring" in the menu comes here: once the cards above have their data, for they push it down.
	const show = () => { if (location.hash === '#recurring') el?.scrollIntoView({ block: 'start' }); };
	const ready = $derived(!!store.snap);
	$effect(() => { if (ready) void settle().then(show); });
	const settle = () => new Promise((ok) => requestAnimationFrame(() => requestAnimationFrame(ok)));
	onMount(() => {
		addEventListener('hashchange', show);
		return () => removeEventListener('hashchange', show);
	});
</script>

{#snippet row(s: any)}
	{@const open = openId === s.id}
	{@const w = shortState(s)}
	<li class:open>
		<button type="button" class="line" aria-expanded={open} aria-label="{s.name}, {s.out ? '' : '+'}{rs(s.amount)}, {stateLine(s)}" onclick={() => (openId = open ? '' : s.id)}>
			<CatAvatar category={s.category} sub={s.subcategory} amount={s.out ? -1 : 1} size={42} badge={false} />
			<span class="nm"><b>{s.name}{#if s.asks?.length}<span class="q">{s.asks.length === 1 ? '1 question' : `${s.asks.length} questions`}</span>{/if}</b><span class="sub" class:late={groupOf(s) === 'late'}>{w.left}</span></span>
			<span class="amt num" class:credit={!s.out}>{s.out ? '-' : '+'}{rs(s.amount)}{#if w.right}<span class="sub">{w.right}</span>{/if}</span>
		</button>
		{#if open}
			<div class="in" transition:slide={dur()}>
				{#if s.lastAmount}<p class="note">Last time {rs(s.lastAmount)}, not {rs(s.amount)}.</p>{/if}
				{#if s.missedOn}<p class="note">No payment seen for {M.formatDate(s.missedOn)}.</p>{/if}
				{#each s.asks ?? [] as a (a.due)}
					{@const one = a.ids.length === 1}
					<div class="ask">
						<p class="aq"><Icon name="question" size={16} /><span>{one ? `Is this the payment for ${M.formatDate(a.due)}?` : `Which one is the payment for ${M.formatDate(a.due)}?`}</span></p>
						<ul class="pays">{#each a.ids as id (id)}{@const t = store.transactions.find((x: any) => x.id === id)}{#if t}
							<li>{#if one}<div class="pay">{@render payRow(t)}</div>
								{:else}<button type="button" class="pay pick" disabled={store.offline} onclick={() => void store.pickRecurring(s, id, a.ids)}>{@render payRow(t)}<span class="radio" aria-hidden="true"></span></button>{/if}</li>{/if}{/each}</ul>
						{#if one}<div class="yn">
							<Button kind="quiet" disabled={store.offline} onclick={() => void store.pickRecurring(s, '', a.ids)}>No</Button>
							<Button kind="main" icon="check" disabled={store.offline} onclick={() => void store.pickRecurring(s, a.ids[0], a.ids)}>Yes, it is</Button>
						</div>
						{:else}<Button small kind="quiet" disabled={store.offline} onclick={() => void store.pickRecurring(s, '', a.ids)}>None of these</Button>{/if}
					</div>
				{/each}
				{#if s.hits.length}
					<p class="lbl">{s.hits.length === 1 ? '1 payment' : `${s.hits.length} payments`} · {rs(s.hits.reduce((n: number, h: any) => n + h.amount, 0))} in all</p>
					<ul class="hits" aria-label="Its payments">{#each allHits[s.id] ? s.hits : s.hits.slice(0, 6) as h (h.id)}<li><button type="button" onclick={() => openTransaction(h.id)}><span class="dot" aria-hidden="true"></span><span>{M.formatFullDate(h.date)}</span><span class="num">{rs(h.amount)}</span><Icon name="right" size={14} /></button></li>{/each}</ul>
					{#if s.hits.length > 6 && !allHits[s.id]}<Button small kind="quiet" onclick={() => (allHits = { ...allHits, [s.id]: true })}>Show all {s.hits.length}</Button>{/if}
				{:else if !s.asks?.length}<p class="dim">No payment of this kind is in your bank data yet.</p>{/if}
				<p class="dim">{[everyWord(s.cadence).replace(/^e/, 'E'), s.account].filter(Boolean).join(' · ')}</p>
				<div class="acts">
					<Button small icon="pencil" disabled={store.offline} onclick={() => (edit = s)}>Change</Button>
					{#if groupOf(s) === 'ended'}<Button small icon="repeat" disabled={store.offline} onclick={() => void store.endRecurring(s, '')}>It goes on</Button>
					{:else}<Button small icon="ban" disabled={store.offline} onclick={() => void store.endRecurring(s, store.today)}>It ended</Button>{/if}
					<Button small kind="quiet" icon="trash" disabled={store.offline} onclick={() => void store.removeRecurring(s)}>Remove</Button>
				</div>
			</div>
		{/if}
	</li>
{/snippet}
{#snippet payRow(t: any)}
	<span class="logo"><BankMark bank={t.bank} size={18} /></span>
	<span class="what"><b>{M.transactionDisplayName(t, store.merchantNames)}</b><small>{M.formatFullDate(t.date)}{t.last4 ? ` · ••${t.last4}` : ''}</small></span>
	<span class="pamt num" class:credit={t.amount > 0}>{rs(Math.abs(t.amount))}</span>
{/snippet}
{#snippet offer(g: any)}
	<li class="offer">
		<CatAvatar category={g.category} sub={g.subcategory} amount={g.out ? -1 : 1} size={42} badge={false} />
		<span class="nm"><b>{g.name}</b><span class="sub">{g.out ? '' : '+'}{rs(g.amount)} {everyWord(g.cadence)} · {g.count} times</span></span>
		<Button small kind="quiet" label="{g.name} is not recurring" disabled={store.offline} onclick={() => void store.dismissRecurring(g)}>No</Button>
		<Button small kind="tonal" label="Add {g.name}" disabled={store.offline} onclick={() => { adding = false; track = g; }}>Add</Button>
	</li>
{/snippet}

<section class="rec" id="recurring" bind:this={el} aria-label="Recurring payments">
	<div class="top">
		<h2>Recurring{#if perMonth}<span class="per"><span class="num">{rs(perMonth)}</span> a month</span>{/if}</h2>
		<Button small icon="plus" onclick={() => (adding = true)}>Add</Button>
	</div>
	{#if often.length}<button type="button" class="look" onclick={() => (adding = true)}><Icon name="sparkle" size={15} /><span>{often.length === 1 ? '1 payee looks' : `${often.length} payees look`} recurring</span><Icon name="right" size={14} /></button>{/if}
	{#if !all.length}<p class="dim empty">No recurring payments yet. Rent, bills and subscriptions show here.</p>{/if}
	{#each groups as g (g.id)}
		{#if g.id === 'ended'}
			<button type="button" class="ended" aria-expanded={showEnded} onclick={() => (showEnded = !showEnded)}>Ended ({g.rows.length}) <Icon name={showEnded ? 'up' : 'down'} size={14} /></button>
		{:else}<h3 class:late={g.id === 'late'}>{g.title}</h3>{/if}
		{#if g.id !== 'ended' || showEnded}<ul class="rows" transition:slide={dur()}>{#each g.rows as s (s.id)}{@render row(s)}{/each}</ul>{/if}
	{/each}
</section>

{#if adding}
	<Sheet title="Add a recurring payment" sub="Payees that come back in your bank data" onclose={() => (adding = false)}>
		{#if !found.length}<p class="dim">Nothing new comes back regularly.</p>{/if}
		<ul class="rows">{#each often as g (g.payeeId + g.out)}{@render offer(g)}{/each}</ul>
		{#if weekly.length}<h3>Every week</h3><ul class="rows">{#each weekly as g (g.payeeId + g.out)}{@render offer(g)}{/each}</ul>{/if}
		<p class="dim">Not here? Open a payment in Transactions, then More, ⋯ and “It comes back regularly”.</p>
	</Sheet>
{/if}
{#if edit}<RecurringForm series={edit} onclose={() => (edit = null)} />{/if}
{#if track}<RecurringForm found={track} onclose={() => (track = null)} />{/if}

<style>
	.rec { display: grid; grid-template-columns: minmax(0, 1fr); scroll-margin-top: calc(72px + env(safe-area-inset-top)); }
	.top { display: flex; justify-content: space-between; align-items: center; gap: 8px; min-height: 44px; }
	h2 { margin: 0; padding-left: 2px; font-size: 15px; font-weight: 700; }
	.per { margin-left: 8px; color: var(--dim-2); font-size: 13px; font-weight: 600; }
	h3 { margin: 0; padding: 12px 14px 6px 2px; color: var(--dim-2); font-size: 13px; font-weight: 600; }
	/* One surface for each group, as the days of Activity. */
	.rec .rows { display: grid; grid-template-columns: minmax(0, 1fr); padding: 4px; border-radius: var(--r-xl); background: var(--surface); }
	@media (min-width: 1100px) { .rec .rows:has(li + li) { grid-template-columns: repeat(2, minmax(0, 1fr)); column-gap: 12px; align-items: start; } }
	h3.late, .sub.late { color: var(--debit); }
	ul { list-style: none; margin: 0; padding: 0; }
	.line { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 68px; padding: 11px 10px; border-radius: var(--r-lg); text-align: left; transition: background-color 120ms var(--ease); }
	.line:active { background: var(--fill-pressed); }
	@media (hover: hover) { .line:hover { background: var(--fill-hover); } }
	.nm { flex: 1; min-width: 0; display: grid; gap: 3px; font-size: 15.5px; line-height: 21px; }
	.nm b { font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.sub { display: block; color: var(--dim-1); font-family: var(--sans); font-size: 13px; font-weight: 500; line-height: 18px; }
	.amt .sub { margin-top: 3px; color: var(--dim-2); font-size: 12px; }
	.amt { flex: none; text-align: right; font-size: 16px; font-weight: 700; line-height: 21px; }
	.credit { color: var(--credit); }
	.in { padding: 0 10px 10px 64px; }
	.in p { margin: 4px 0; font-size: 13px; }
	.note { color: var(--pending); font-weight: 600; }
	.dim { color: var(--dim-2); font-size: 13px; }
	.empty { margin: 8px 0; }
	.q { margin-left: 8px; padding: 1px 8px; border-radius: 999px; background: var(--accent-container); color: var(--accent-text); font-size: 11px; font-weight: 700; vertical-align: middle; }
	.ask { display: grid; gap: 12px; padding: 14px; border-radius: var(--r-lg); background: color-mix(in srgb, var(--accent-container) 55%, var(--surface)); border: 1px solid color-mix(in srgb, var(--accent-text) 16%, transparent); }
	.aq { display: flex; gap: 8px; align-items: center; margin: 0; color: var(--fg); font-size: 14px; font-weight: 700; }
	.aq :global(svg) { flex: none; color: var(--accent-text); }
	.pays { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
	.pay { width: 100%; box-sizing: border-box; display: grid; grid-template-columns: 36px minmax(0, 1fr) auto; align-items: center; gap: 12px; min-height: 60px; padding: 10px 12px; border-radius: var(--r-md); background: var(--surface); color: var(--fg); font: inherit; text-align: left; }
	.pay.pick { grid-template-columns: 36px minmax(0, 1fr) auto 20px; }
	.radio { width: 18px; height: 18px; border-radius: 50%; border: 2px solid var(--dim-2); box-sizing: border-box; }
	@media (hover: hover) { .pay.pick:hover .radio { border-color: var(--accent-text); } }
	.pamt { font-size: 15px; font-weight: 600; }
	.pamt.credit { color: var(--credit); }
	.yn { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
	.yn :global(button) { width: 100%; justify-content: center; }
	.logo { display: grid; place-items: center; width: 36px; height: 36px; border-radius: 50%; background: var(--chip); }
	.what { display: grid; min-width: 0; }
	.what b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 14px; font-weight: 600; }
	.what small { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--dim-1); font-size: 12px; }
	.lbl { margin: 4px 0 0; color: var(--dim-1); font-size: 12px; font-weight: 600; }
	.hits .dot { width: 8px; height: 8px; border-radius: 50%; background: var(--credit); flex: none; }
	.hits button { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 40px; font-size: 13px; text-align: left; border-radius: var(--r-sm); }
	.hits button > span:nth-child(2) { flex: 1; }
	@media (hover: hover) { .hits button:hover { background: var(--fill-hover); } }
	.acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 8px; }
	.look { display: flex; align-items: center; gap: 8px; width: 100%; min-height: 44px; padding: 0 14px; border-radius: var(--r-xl); background: var(--accent-container); color: var(--accent-text); font-size: 13px; font-weight: 600; text-align: left; }
	.look span { flex: 1; }
	.ended { display: flex; align-items: center; gap: 6px; min-height: 44px; padding: 0 12px; color: var(--dim-2); font-size: 13px; font-weight: 700; }
	.offer { display: flex; align-items: center; gap: 10px; min-height: 68px; }
	@media (max-width: 639px) { .in { padding-left: 10px; } }
</style>
