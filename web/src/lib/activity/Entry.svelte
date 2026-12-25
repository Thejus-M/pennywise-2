<script lang="ts">
	// One line of Activity in two short rows: the payment, and under it what changed. A tap opens the details
	// in place: every element, the undo and the way to the payment. A swipe to the left takes the change back.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { slide } from 'svelte/transition';
	import { quintOut, reduced, swipeRow } from '#lib/motion.ts';
	import Button from '#lib/ui/Button.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { day, isoDay, time } from '#lib/format.ts';
	import { openTransaction } from '#lib/open.ts';
	import { store, M } from '#lib/store.svelte.ts';
	import { byItem, canUndo as undoable, categoryOf, gistOf, iconFor, type Change, type Entry, type Item, type Line } from './entries.ts';

	let { line, today, fresh = false, working = '', single = false, load, onundo, onhistory }: {
		line: Line; /** The day of its group. */ today: string; /** It came while the page was open: it slides in. */ fresh?: boolean; working?: string;
		/** The page shows one payment only: its name is the title of the page. */ single?: boolean;
		/** The whole entry: all payments and each element. */ load?: (id: string) => Promise<Entry | null>;
		onundo: (id: string) => void; /** All changes of this payment. */ onhistory?: (txn: string) => void;
	} = $props();
	const e = $derived(line.e);
	/** The whole entries that were asked for, by their id. */
	let whole = $state<Record<string, Entry>>({});
	let asking = $state('');
	let failed = $state(false);
	const one = $derived(line.count === 1 && line.items.length === 1 ? (whole[e.cmd_id]?.items[0] ?? line.items[0]) : null);
	const payOf = (it: Item) => store.transactions.find((t: any) => t.id === it.txn_id);
	const pay = $derived(one ? payOf(one) : null);
	const name = (it: Item, t: any) => (t ? M.transactionDisplayName(t, store.merchantNames) : it.name);
	const icon = $derived(iconFor(e.name) ?? 'info');
	const canUndo = $derived(line.run.length === 1 && undoable(e) && !store.offline);
	const several = $derived(line.run.length > 1);
	/** Undo takes the whole change back, also for the payments that are not on this page. */
	const act = $derived(e.is_undo && !e.title.startsWith('Put again') ? 'Bring it back' : (e.total ?? 1) > 1 ? `Undo for all ${e.total}` : 'Undo');
	const busy = $derived(working === e.cmd_id);
	const gist = $derived(one ? gistOf(line.items[0].changes) : null);
	let open = $state(false);
	const opens = $derived(!!one || several || line.items.length > 0 || canUndo);
	async function fill(id: string) {
		if (!load || whole[id] || asking) return;
		asking = id;
		failed = false;
		try {
			const w = await load(id);
			if (w) whole[id] = w;
		} catch (err) {
			console.error('activity details', err);
			failed = true;
		} finally {
			asking = '';
		}
	}
	function tap() {
		if (!opens) return;
		open = !open;
		// A list of changes says a bill edit short, and names only the first payments of a big one.
		if (open && !several && !single && (e.more || e.items.some((i) => i.changes.some((c) => c.label === 'Bill')))) void fill(e.cmd_id);
	}
	const back = () => { if (canUndo && !working) onundo(e.cmd_id); };
	const out = (amount: string) => /^[-−]/.test(amount);
</script>

{#snippet value(label: string, words: string, old = false, size = 20)}
	{#if label === 'Category' && words !== 'Not set'}{@const c = categoryOf(words)}<span class="cat" class:old><CatAvatar category={c.category} sub={c.sub} amount={-1} {size} badge={false} /><span class="w">{c.sub || words}</span></span>
	{:else}<span class="w" class:old>{words}</span>{/if}
{/snippet}
{#snippet change(c: Change, short = false)}
	{#if c.from !== null && c.to !== null}{#if short ? c.label !== 'Category' && c.label !== 'Note' : true}<span class="lab">{c.label}</span>{/if}{@render value(c.label, c.from, true, short ? 16 : 20)}<span class="sr-only"> is now </span><Icon name="arrow" size={12} />{@render value(c.label, c.to, false, short ? 16 : 20)}
	{:else if short}<span class="w">{c.label === 'Note' || c.label === 'Review' ? '' : `${c.label}: `}{c.text}</span>
	{:else}{#if c.label !== 'Review'}<span class="lab">{c.label}</span>{/if}<span class="w">{c.text}</span>{/if}
{/snippet}
{#snippet undo(r: Entry)}
	{#if undoable(r) && !store.offline}<Button small kind="quiet" busy={working === r.cmd_id} disabled={!!working && working !== r.cmd_id} label="Undo: {r.title}, {time(r.at)}" onclick={() => { if (!working) onundo(r.cmd_id); }}>Undo</Button>{/if}
{/snippet}
{#snippet elements(it: Item)}
	{#each byItem(it.changes) as g (g.item)}
		{#if g.item}<p class="item">{g.item}</p>{/if}
		{#each g.changes as c, k (k)}<p class="chg" class:in-item={!!g.item}>{@render change(c)}</p>{/each}
	{/each}
{/snippet}

<li class:undone={e.undone} in:slide={{ duration: fresh && !reduced() ? 260 : 0, easing: quintOut }} use:swipeRow={{ left: canUndo ? { label: act, tone: 'warn', run: back } : undefined }}>
	<div class="in">
		<button type="button" class="main" disabled={!opens} aria-expanded={opens ? open : undefined} onclick={tap}>
			{#if one && !single}<span class="av"><CatAvatar category={pay?.transferId ? '' : (pay?.category ?? '')} sub={pay?.subcategory} amount={out(one.amount) ? -1 : 1} transfer={!!(pay?.transferId || pay?.transferSelf)} parts={pay?.categoryParts} size={36} badge={false} /></span>
			{:else}<span class="av ic"><Icon name={icon} size={18} /></span>{/if}
			<span class="txt">
				<b>{one && !single ? name(one, pay) : line.title}</b>
				<span class="sub">
					{#if e.undone}<Icon name="undo" size={13} /><span class="w">Taken back</span>
					{:else if gist}{@render change(gist.c, true)}{#if gist.more}<span class="src">+{gist.more}</span>{/if}
					{:else if one && !single}<span class="w">{line.title}</span>
					{:else if line.count > 1}<span class="w">{line.count} payments{e.source !== 'You' ? ` · ${e.source}` : ''}</span>
					{:else}<span class="w">{e.source}</span>{/if}
				</span>
			</span>
			<span class="right">
				{#if one?.amount && !single}<span class="num" class:debit={out(one.amount)} class:credit={!out(one.amount)}>{one.amount}</span>{/if}
				<time datetime={e.at}>{time(e.at)}</time>
			</span>
		</button>
		{#if open}
			<div class="more" transition:slide={{ duration: reduced() ? 0 : 200, easing: quintOut }}>
				{#if one}
					<p class="dim">{[single ? '' : line.title, e.source === 'You' || (single && !gist) ? '' : e.source].filter(Boolean).join(' · ')}</p>
					{@render elements(one)}
				{:else}
					<ul class="pays">
						{#each line.run as r (r.cmd_id)}{@const full = whole[r.cmd_id] ?? r}
						{#each full.items as it (it.txn_id)}{@const t = payOf(it)}
							<li><div class="pay"><button type="button" onclick={() => openTransaction(it.txn_id)}>
								<span class="txt"><b>{name(it, t)}</b><span class="sub">{[it.date && day(it.date), it.account].filter(Boolean).join(' · ')}</span></span>
								<span class="num" class:debit={out(it.amount)} class:credit={!out(it.amount)}>{it.amount}</span>
							</button>{#if several && full.items.length === 1 && !full.more}{@render undo(r)}{/if}</div>
							{#if it.changes.length}<div class="el">{@render elements(it)}</div>{/if}</li>
						{/each}
						<!-- Each change of a run has its own undo. -->
						{#if full.more || (several && full.items.length > 1 && undoable(r))}<li class="undo">
							{#if full.more}<Button small kind="quiet" busy={asking === r.cmd_id} onclick={() => void fill(r.cmd_id)}>Show {full.more} more</Button>{:else}<span class="dim w">{r.title} · {time(r.at)}</span>{/if}
							{#if several}{@render undo(r)}{/if}
						</li>{/if}
						{/each}
					</ul>
				{/if}
				{#if failed}<p class="dim" role="alert">The details did not load.</p>{/if}
				{#if e.undone_at}<p class="dim">Taken back {isoDay(e.undone_at) === today ? `at ${time(e.undone_at)}` : `on ${day(isoDay(e.undone_at))}`}</p>
				{:else if e.changed_later && !several}<p class="dim">Changed again later. Undo the newer change first.</p>{/if}
				{#if canUndo || (one && !single)}
					<div class="acts">
						{#if canUndo}<Button small kind="tonal" icon="undo" {busy} disabled={!!working && !busy} label="{act}: {e.title}{one ? ', ' + name(one, pay) : ''}" onclick={back}>{act}</Button>{/if}
						{#if one && !single}
							<Button small kind="quiet" onclick={() => openTransaction(one.txn_id)}>Open payment</Button>
							{#if onhistory}<Button small kind="quiet" onclick={() => onhistory(one.txn_id)}>All its changes</Button>{/if}
						{/if}
					</div>
				{/if}
			</div>
		{/if}
	</div>
</li>

<style>
	li { position: relative; list-style: none; min-width: 0; border-radius: var(--r-lg); }
	.in { border-radius: var(--r-lg); background: var(--surface); }
	.main { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 52px; padding: 6px 10px; border-radius: var(--r-lg); text-align: left; color: var(--fg); transition: background-color 120ms var(--ease); }
	.main:disabled { opacity: 1; cursor: default; }
	.main:not(:disabled):active, .pays button:active { background: var(--fill-pressed); }
	@media (hover: hover) { .main:not(:disabled):hover, .pays button:hover { background: var(--fill-hover); } }
	.av { flex: none; }
	.ic { display: grid; place-items: center; width: 36px; height: 36px; border-radius: 50%; background: var(--chip); color: var(--dim-1); }
	.txt { flex: 1; min-width: 0; display: grid; gap: 1px; }
	b { font-size: 14.5px; font-weight: 600; line-height: 20px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	/* The change stays on one line: the new value is the last to be cut. */
	.sub { display: flex; align-items: center; gap: 5px; min-width: 0; color: var(--dim-1); font-size: 13px; line-height: 18px; white-space: nowrap; }
	.sub :global(svg), .chg :global(svg) { flex: none; color: var(--dim-2); }
	.sub .w { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
	.sub .old { flex: 0 1.5 auto; }
	.src { flex: none; padding: 0 6px; border-radius: 999px; background: var(--chip); font-size: 11.5px; }
	.right { flex: none; display: grid; justify-items: end; gap: 1px; }
	.num { font-size: 14px; font-weight: 700; white-space: nowrap; }
	.debit { color: var(--debit); }
	.credit { color: var(--credit); }
	time { color: var(--dim-2); font-size: 12px; font-variant-numeric: tabular-nums; }
	.more { display: grid; gap: 4px; padding: 2px 10px 10px 56px; }
	p { margin: 0; }
	.chg { display: flex; flex-wrap: wrap; align-items: center; gap: 3px 7px; font-size: 13.5px; line-height: 20px; min-width: 0; }
	.chg .w { min-width: 0; overflow-wrap: anywhere; }
	.item { padding-top: 4px; font-size: 13.5px; font-weight: 600; overflow-wrap: anywhere; }
	.in-item { padding-left: 10px; }
	.cat { display: inline-flex; align-items: center; gap: 5px; min-width: 0; }
	.old { color: var(--dim-2); }
	.lab, .dim { color: var(--dim-2); font-size: 13px; }
	.lab { flex: none; }
	.dim:empty { display: none; }
	.acts { display: flex; flex-wrap: wrap; gap: 4px 6px; padding-top: 4px; }
	.pays { margin: 0; padding: 0; }
	.pay { display: flex; align-items: center; }
	.pay > button:first-child { flex: 1; min-width: 0; }
	.pays .pay > button:first-child { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 44px; padding: 4px 8px; border-radius: var(--r-md); text-align: left; color: var(--fg); }
	.pays b { font-size: 14px; }
	.el { display: grid; gap: 2px; padding: 0 8px 6px; }
	.undo { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding-left: 8px; }
	.undone .main b { opacity: 0.6; text-decoration: line-through; text-decoration-thickness: 1px; }
	.undone .chg { opacity: 0.6; }
	@media (max-width: 599px) { .more { padding-left: 14px; } .pays { margin: 0 -6px; } }
</style>
