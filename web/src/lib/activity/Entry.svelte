<script lang="ts">
	// One line of Activity in two short rows: the payment, and under it what changed. A tap opens the details
	// in place: every element, the undo and the way to the payment. On a wide screen the list only picks the
	// line (`onpick`), and the same line stands beside the list, open (`detail`).
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import { slide } from 'svelte/transition';
	import { quintOut, reduced } from '#lib/motion.ts';
	import Button from '#lib/ui/Button.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { day, isoDay, time } from '#lib/format.ts';
	import { openTransaction } from '#lib/open.ts';
	import { store, M } from '#lib/store.svelte.ts';
	import Facts from './Facts.svelte';
	import { canUndo as undoable, categoryOf, iconFor, type Entry, type Item, type Line } from './entries.ts';
	import { gistOf, isCategory } from './facts.ts';

	let { line, today, fresh = false, working = '', single = false, load, onundo, onhistory, onpick, picked = false, detail = false }: {
		line: Line; /** The day of its group. */ today: string; /** It came while the page was open: it slides in. */ fresh?: boolean; working?: string;
		/** The page shows one payment only: its name is the title of the page. */ single?: boolean;
		/** The whole entry: all payments and each element. */ load?: (id: string) => Promise<Entry | null>;
		onundo: (id: string) => void; /** All changes of this payment. */ onhistory?: (txn: string) => void;
		/** Wide screen: the details are beside the list. */ onpick?: () => void; picked?: boolean; /** This is the open one beside the list. */ detail?: boolean;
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
	let opened = $state(false);
	const open = $derived(detail || (opened && !onpick));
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
		if (onpick) return onpick();
		opened = !opened;
		look();
	}
	function look() {
		// A list of changes says a bill edit short, and names only the first payments of a big one.
		if (open && !several && !single && (e.more || e.items.some((i) => i.changes.some((c) => c.label === 'Bill')))) void fill(e.cmd_id);
	}
	onMount(() => { if (detail) look(); });
	const back = () => { if (canUndo && !working) onundo(e.cmd_id); };
	const out = (amount: string) => /^[-−]/.test(amount);
</script>

{#snippet short(g: NonNullable<typeof gist>)}
	{@const s = g.say}
	{#if isCategory(s)}{#if s.was}<span class="cat old">{@render cat(s.was)}</span><span class="sr-only"> is now </span><Icon name="arrow" size={12} />{/if}<span class="cat">{@render cat(s.text)}</span>
	{:else}<Icon name={g.fact.icon} size={13} /><span class="w">{[s.text || g.fact.label, s.amount].filter(Boolean).join(' ')}</span>{/if}
	{#if g.more}<span class="src">+{g.more}</span>{/if}
{/snippet}
{#snippet cat(words: string)}{@const c = categoryOf(words)}<CatAvatar category={c.category} sub={c.sub} amount={-1} size={16} badge={false} /><span class="w">{c.sub || words}</span>{/snippet}
{#snippet undo(r: Entry)}
	{#if undoable(r) && !store.offline}<Button small kind="quiet" busy={working === r.cmd_id} disabled={!!working && working !== r.cmd_id} label="Undo: {r.title}, {time(r.at)}" onclick={() => { if (!working) onundo(r.cmd_id); }}>Undo</Button>{/if}
{/snippet}
{#snippet face(it: Item, t: any, size: number)}<CatAvatar category={t?.transferId ? '' : (t?.category ?? '')} sub={t?.subcategory} amount={out(it.amount) ? -1 : 1} transfer={!!(t?.transferId || t?.transferSelf)} parts={t?.categoryParts} {size} badge={false} />{/snippet}

<svelte:element this={detail ? 'div' : 'li'} class="line" class:undone={e.undone} class:detail class:picked in:slide={{ duration: fresh && !reduced() ? 260 : 0, easing: quintOut }}>
	<div class="in">
		<button type="button" class="main" disabled={!opens || detail} aria-expanded={opens && !onpick && !detail ? open : undefined} aria-current={picked || undefined} onclick={tap}>
			{#if one && !single}<span class="av">{@render face(one, pay, 44)}</span>
			{:else}<span class="av ic"><Icon name={icon} size={20} /></span>{/if}
			<span class="txt">
				<b>{one && !single ? name(one, pay) : line.title}</b>
				<span class="sub">
					{#if e.undone}<Icon name="undo" size={13} /><span class="w">Taken back</span>
					{:else if gist && !open}{@render short(gist)}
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
					<Facts changes={one.changes} />
				{:else}
					<ul class="pays">
						{#each line.run as r (r.cmd_id)}{@const full = whole[r.cmd_id] ?? r}
						{#each full.items as it (it.txn_id)}{@const t = payOf(it)}
							<li><div class="pay"><button type="button" onclick={() => openTransaction(it.txn_id)}>
								<span class="av">{@render face(it, t, 36)}</span>
								<span class="txt"><b>{name(it, t)}</b><span class="sub"><span class="w">{[it.date && day(it.date), it.account].filter(Boolean).join(' · ')}</span></span></span>
								<span class="num" class:debit={out(it.amount)} class:credit={!out(it.amount)}>{it.amount}</span>
							</button>{#if several && full.items.length === 1 && !full.more}{@render undo(r)}{/if}</div>
							{#if it.changes.length}<Facts changes={it.changes} />{/if}</li>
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
							<Button small kind="normal" icon="card" label="Open the payment {name(one, pay)}" onclick={() => openTransaction(one.txn_id)}>Open</Button>
							{#if onhistory}<Button small kind="normal" icon="clock" label="All changes of {name(one, pay)}" onclick={() => onhistory(one.txn_id)}>History</Button>{/if}
						{/if}
					</div>
				{/if}
			</div>
		{/if}
	</div>
</svelte:element>

<style>
	.line { position: relative; list-style: none; min-width: 0; border-radius: var(--r-lg); }
	.in { border-radius: var(--r-lg); background: var(--surface); }
	.main { display: flex; align-items: center; gap: 14px; width: 100%; min-height: 72px; padding: 12px; border-radius: var(--r-lg); text-align: left; color: var(--fg); transition: background-color 120ms var(--ease); }
	.main:disabled { opacity: 1; cursor: default; }
	.main:not(:disabled):active, .pays button:active { background: var(--fill-pressed); }
	@media (hover: hover) { .main:not(:disabled):hover, .pays button:hover { background: var(--fill-hover); } }
	.av { flex: none; }
	.ic { display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: var(--chip); color: var(--dim-1); }
	.txt { flex: 1; min-width: 0; display: grid; gap: 3px; }
	b { font-size: 16px; font-weight: 600; line-height: 22px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	/* The change stays on one line: the new value is the last to be cut. */
	.sub { display: flex; align-items: center; gap: 5px; min-width: 0; color: var(--dim-1); font-size: 14px; line-height: 20px; white-space: nowrap; }
	.sub :global(svg) { flex: none; color: var(--dim-2); }
	.sub .w { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
	.sub .old { flex: 0 1.5 auto; }
	.src { flex: none; padding: 0 6px; border-radius: 999px; background: var(--chip); font-size: 11.5px; }
	.right { flex: none; display: grid; justify-items: end; gap: 3px; }
	.num { font-size: 16px; line-height: 22px; font-weight: 700; white-space: nowrap; }
	.debit { color: var(--debit); }
	.credit { color: var(--credit); }
	time { color: var(--dim-2); font-size: 13px; line-height: 20px; font-variant-numeric: tabular-nums; }
	/* An open change stands apart from the next one. */
	li:has(.more):not(:last-child) { padding-bottom: 8px; }
	.more { display: grid; gap: 12px; padding: 2px 12px 16px 70px; }
	.picked .in { background: var(--accent-container); }
	/* Beside the list: the full name, and the details take the whole width. */
	.detail .main { padding: 4px 4px 16px; }
	.detail b { white-space: normal; overflow-wrap: anywhere; }
	.detail .more { padding: 0 4px; }
	p { margin: 0; }
	.cat { display: inline-flex; align-items: center; gap: 5px; min-width: 0; }
	.old { color: var(--dim-2); }
	.dim { color: var(--dim-2); font-size: 13px; }
	.dim:empty { display: none; }
	.acts { display: flex; flex-wrap: wrap; gap: 8px; }
	.pays { margin: 0; padding: 0; list-style: none; }
	.pay { display: flex; align-items: center; }
	.pay > button:first-child { flex: 1; min-width: 0; }
	.pays .pay > button:first-child { display: flex; align-items: center; gap: 10px; width: 100%; min-height: 44px; padding: 4px 0; border-radius: var(--r-md); text-align: left; color: var(--fg); }
	.pays b, .pays .num { font-size: 15px; }
	.pays { display: grid; gap: 8px; }
	.pays li { min-width: 0; }
	.undo { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding-left: 8px; }
	.undone .main b { opacity: 0.6; text-decoration: line-through; text-decoration-thickness: 1px; }
	.undone .more :global(.facts) { opacity: 0.6; }
	@media (max-width: 599px) { .more { padding-left: 12px; } .acts > :global(*) { flex: 1; } }
</style>
