<script lang="ts">
	// One line of Activity, built like a row of Transactions: the category circle, the name, the amount.
	// Under it what changed. A tap opens the payment, or the payments of a line that has several; a swipe
	// to the left takes the change back, like the button.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { slide } from 'svelte/transition';
	import { quintOut, reduced, swipeRow } from '#lib/motion.ts';
	import Button from '#lib/ui/Button.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { day, isoDay, time } from '#lib/format.ts';
	import { openTransaction } from '#lib/open.ts';
	import { store, M } from '#lib/store.svelte.ts';
	import { canUndo as undoable, categoryOf, iconFor, namesOf, type Item, type Line } from './entries.ts';

	let { line, today, fresh = false, working = '', onundo }: { line: Line; /** The day of its group. */ today: string; /** It came while the page was open: it slides in. */ fresh?: boolean; working?: string; onundo: (id: string) => void } = $props();
	const e = $derived(line.e);
	const one = $derived(line.count === 1 && line.items.length === 1 ? line.items[0] : null);
	const payOf = (it: Item) => store.transactions.find((t: any) => t.id === it.txn_id);
	const pay = $derived(one ? payOf(one) : null);
	const name = (it: Item, t: any) => (t ? M.transactionDisplayName(t, store.merchantNames) : it.name);
	const icon = $derived(iconFor(e.name) ?? 'info');
	const canUndo = $derived(line.run.length === 1 && undoable(e) && !store.offline);
	const act = $derived(e.is_undo && !e.title.startsWith('Put again') ? 'Bring it back' : 'Undo');
	const busy = $derived(working === e.cmd_id);
	let open = $state(false);
	const several = $derived(line.run.length > 1);
	const opens = $derived(!!one || several || line.items.length > 0);
	function tap() {
		if (one) openTransaction(one.txn_id);
		else if (opens) open = !open;
	}
	const back = () => { if (canUndo && !working) onundo(e.cmd_id); };
	const out = (amount: string) => /^[-−]/.test(amount);
</script>

{#snippet value(label: string, words: string, old = false)}
	{#if label === 'Category'}{@const c = categoryOf(words)}<span class="cat" class:old><CatAvatar category={c.category} sub={c.sub} amount={-1} size={22} badge={false} />{c.sub || words}</span>
	{:else}<span class:old>{words}</span>{/if}
{/snippet}
{#snippet changes(it: Item)}
	{#each it.changes as c, k (k)}
		<p class="chg">
			{#if c.from !== null && c.to !== null}{#if c.label !== 'Category' && c.label !== 'Note'}<span class="lab">{c.label}</span>{/if}{@render value(c.label, c.from, true)}<span class="sr-only"> is now </span><Icon name="arrow" size={13} />{@render value(c.label, c.to)}
			{:else}{c.text}{/if}
		</p>
	{/each}
{/snippet}

<li class:undone={e.undone} in:slide={{ duration: fresh && !reduced() ? 260 : 0, easing: quintOut }} use:swipeRow={{ left: canUndo ? { label: act, tone: 'warn', run: back } : undefined }}>
	<div class="in">
		<button type="button" class="main" disabled={!opens} aria-expanded={!one && opens ? open : undefined} onclick={tap}>
			{#if one}<span class="av"><CatAvatar category={pay?.transferId ? '' : (pay?.category ?? '')} sub={pay?.subcategory} amount={out(one.amount) ? -1 : 1} transfer={!!(pay?.transferId || pay?.transferSelf)} parts={pay?.categoryParts} size={40} /></span>
			{:else}<span class="av ic"><Icon name={icon} size={20} /></span>{/if}
			<span class="txt">
				<b>{one ? name(one, pay) : line.title}</b>
				{#if one}<span class="sub"><Icon name={icon} size={13} />{line.title}{#if e.source !== 'You'}<span class="src">{e.source}</span>{/if}</span>
				{:else}<span class="sub">{#if line.count}{namesOf(line.items, line.count)}{:else}{e.source}{/if}</span>{/if}
			</span>
			<span class="right">
				{#if one?.amount}<span class="num" class:debit={out(one.amount)} class:credit={!out(one.amount)}>{one.amount}</span>{/if}
				<time datetime={e.at}>{time(e.at)}</time>
			</span>
			{#if !one && opens}<span class="chev" class:open><Icon name="down" size={15} /></span>{/if}
		</button>
		{#if (one && one.changes.length) || canUndo || e.undone_at || e.changed_later}
			<div class="more">
				<div class="chgs">
					{#if one}{@render changes(one)}{/if}
					{#if e.undone_at}<p class="dim">Taken back {isoDay(e.undone_at) === today ? `at ${time(e.undone_at)}` : `on ${day(isoDay(e.undone_at))}`}</p>
					{:else if e.changed_later && line.run.length === 1}<p class="dim">Changed again later. Undo the newer change first.</p>{/if}
				</div>
				{#if canUndo}<Button small kind="quiet" {busy} disabled={!!working && !busy} label="{act}: {e.title}{one ? ', ' + one.name : ''}" onclick={back}>{act}</Button>{/if}
			</div>
		{/if}
		{#if open && !one}
			<ul class="pays" transition:slide={{ duration: reduced() ? 0 : 220, easing: quintOut }}>
				{#each line.run as r (r.cmd_id)}
				{#each r.items as it, k (k)}{@const t = payOf(it)}
					<li><button type="button" onclick={() => openTransaction(it.txn_id)}>
						<CatAvatar category={t?.transferId ? '' : (t?.category ?? '')} sub={t?.subcategory} amount={out(it.amount) ? -1 : 1} transfer={!!(t?.transferId || t?.transferSelf)} parts={t?.categoryParts} size={32} badge={false} />
						<span class="txt"><b>{name(it, t)}</b><span class="sub">{[it.date && day(it.date), it.account].filter(Boolean).join(' · ')}</span>{@render changes(it)}</span>
						<span class="num" class:debit={out(it.amount)} class:credit={!out(it.amount)}>{it.amount}</span>
					</button></li>
				{/each}
				{#if r.more}<li class="dim">and {r.more} more</li>{/if}
				<!-- Each change of a run has its own undo. -->
				{#if several && undoable(r) && !store.offline}<li class="undo"><span class="dim">{r.title} · {time(r.at)}</span><Button small kind="quiet" busy={working === r.cmd_id} disabled={!!working && working !== r.cmd_id} label="Undo: {r.title}, {time(r.at)}" onclick={() => { if (!working) onundo(r.cmd_id); }}>Undo</Button></li>{/if}
				{/each}
			</ul>
		{/if}
	</div>
</li>

<style>
	li { position: relative; list-style: none; border-radius: var(--r-lg); }
	.in { border-radius: var(--r-lg); background: var(--surface); }
	.main { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 60px; padding: 8px 12px; border-radius: var(--r-lg); text-align: left; color: var(--fg); transition: background-color 120ms var(--ease); }
	.main:disabled { opacity: 1; cursor: default; }
	.main:not(:disabled):active, .pays button:active { background: var(--fill-pressed); }
	@media (hover: hover) { .main:not(:disabled):hover, .pays button:hover { background: var(--fill-hover); } }
	.av { flex: none; }
	.ic { display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; background: var(--chip); color: var(--dim-1); }
	.txt { flex: 1; min-width: 0; display: grid; gap: 2px; }
	b { font-size: 15px; font-weight: 600; overflow-wrap: anywhere; }
	.main b { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 2; line-clamp: 2; overflow: hidden; }
	.sub { display: flex; align-items: center; gap: 5px; min-width: 0; color: var(--dim-2); font-size: 13px; overflow-wrap: anywhere; }
	.src { padding: 0 7px; border-radius: 999px; background: var(--chip); font-size: 11.5px; line-height: 18px; white-space: nowrap; }
	.right { flex: none; display: grid; justify-items: end; gap: 2px; }
	.num { font-size: 14.5px; font-weight: 700; white-space: nowrap; }
	.debit { color: var(--debit); }
	.credit { color: var(--credit); }
	time { color: var(--dim-2); font-size: 12.5px; font-variant-numeric: tabular-nums; }
	.chev { flex: none; color: var(--dim-2); transition: transform var(--t-mid) var(--ease-out); }
	.chev.open { transform: rotate(180deg); }
	.more { display: flex; align-items: center; gap: 8px; min-height: 36px; padding: 0 8px 8px 64px; }
	.chgs { flex: 1; min-width: 0; display: grid; gap: 4px; }
	p { margin: 0; }
	.chg { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 7px; font-size: 13.5px; line-height: 20px; overflow-wrap: anywhere; min-width: 0; }
	.chg > span { min-width: 0; }
	.chg :global(svg) { color: var(--dim-2); }
	.cat { display: inline-flex; align-items: center; gap: 6px; }
	.old { color: var(--dim-2); }
	.lab, .dim { color: var(--dim-2); font-size: 13px; }
	.pays { margin: 0; padding: 0 0 8px 40px; }
	.pays button { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 48px; padding: 6px 12px; border-radius: var(--r-md); text-align: left; color: var(--fg); }
	.pays b { font-size: 14px; }
	.pays .dim { padding: 6px 12px; }
	.undo { display: flex; align-items: center; justify-content: space-between; padding-right: 8px; }
	.undone .main b, .undone .chg { opacity: 0.6; text-decoration: line-through; text-decoration-thickness: 1px; }
	@media (max-width: 599px) { .pays { padding-left: 8px; } }
	@media (prefers-reduced-motion: reduce) { .chev { transition: none; } }
</style>
