<script lang="ts">
	// Activity: every saved change to a payment, newest first. Nothing here is deleted: the log is read
	// from the vault's command log and history. An undo is its own line and can be taken back too.
	// What the bank said has no undo (the server decides, `can_undo`).
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { onMount, untrack } from 'svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { p2, P2Error, commandWithId } from '#lib/p2/client.ts';
	import { day, dayLong, isoDay } from '#lib/format.ts';
	import { openTransaction } from '#lib/open.ts';
	import EntryRow from '#lib/activity/Entry.svelte';
	import { keepKeys, linesOf, type Entry } from '#lib/activity/entries.ts';
	import Icon from '#lib/ui/Icon.svelte';

	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';

	type Show = 'all' | 'mine' | 'auto';
	const PAGE = 50;
	const KIND = { all: 'all', mine: 'manual', auto: 'auto' } as const;

	const show = $derived.by((): Show => {
		const s = page.url.searchParams.get('show');
		return s === 'mine' || s === 'auto' ? s : 'all';
	});
	const txn = $derived(page.url.searchParams.get('txn') ?? '');
	const find = $derived(page.url.searchParams.get('find') ?? '');

	let entries = $state<Entry[]>([]);
	let ready = $state(false);
	/** The newest change of the last look: what is above it slides in. */
	let seen = $state(Infinity);
	let loading = $state(false);
	let slow = $state(false);
	let more = $state(false);
	let failed = $state<'' | 'first' | 'older'>('');
	let working = $state('');
	let sentinel = $state<HTMLElement>();
	let ask = 0;
	/** The question on its way: a new one stops it, so that the server does not work for nobody. */
	let asking: AbortController | undefined;
	let tries = $state(0);
	/** It waits to ask again: still loading, for the end of the list and for the eye. */
	let waiting = $state(false);
	let retry: ReturnType<typeof setTimeout> | undefined;
	const TRIES = 3;

	const path = (limit: number, before?: number) => {
		const q = new URLSearchParams({ limit: String(limit), kind: KIND[show] });
		if (before) q.set('before', String(before));
		if (txn) q.set('txn', txn);
		if (find) q.set('find', find);
		return `/views/activity?${q}`;
	};
	// Only the newest question counts: an older answer that comes late is dropped.
	async function load(before?: number, keep = false) {
		const mine = ++ask;
		clearTimeout(retry);
		waiting = false;
		asking?.abort();
		const on = (asking = new AbortController());
		loading = true;
		const wait = setTimeout(() => (slow = mine === ask), 300);
		const limit = keep ? Math.min(200, Math.max(PAGE, entries.length + 1)) : PAGE;
		try {
			const r = await p2<{ entries: Entry[] }>(path(limit, before), { signal: on.signal });
			if (mine !== ask) return;
			if (before) entries = [...entries, ...r.entries];
			else if (keep && entries.length >= limit) {
				// More rows are open than one answer holds: renew the top, keep the rest.
				const got = new Set(r.entries.map((e) => e.cmd_id));
				entries = [...r.entries, ...entries.filter((e) => !got.has(e.cmd_id))];
			} else entries = r.entries;
			if (!keep || r.entries.length < limit) more = r.entries.length === limit;
			failed = '';
			tries = 0;
			ready = true;
			setTimeout(() => (seen = entries[0]?.seq ?? 0), 400);
		} catch (e) {
			if (mine !== ask) return;
			console.error('activity', e);
			// A busy server: ask again by itself, a few times.
			if (!store.offline && tries < TRIES) {
				tries++;
				waiting = true;
				retry = setTimeout(() => void load(before, keep), 1500 * tries);
			} else {
				tries = 0;
				failed = before ? 'older' : 'first';
			}
		} finally {
			clearTimeout(wait);
			if (mine === ask) [loading, slow] = [false, waiting];
		}
	}
	// A new filter in the address: the old rows fade until the new ones are here.
	$effect(() => {
		void [show, txn, find];
		untrack(() => load());
	});
	$effect(() => {
		// Look again after each page: many changes can fold into one line, and then the end stays in view.
		if (!sentinel || loading || waiting || failed) return;
		const io = new IntersectionObserver((hit) => hit[0].isIntersecting && older(), { rootMargin: '600px 0px' });
		io.observe(sentinel);
		return () => io.disconnect();
	});
	const older = () => {
		if (more && !loading && !waiting && entries.length) void load(entries[entries.length - 1].seq);
	};

	function set(part: Record<string, string>) {
		const u = new URL(page.url.href);
		for (const [k, v] of Object.entries(part)) v ? u.searchParams.set(k, v) : u.searchParams.delete(k);
		void goto(u.pathname + u.search, { replace: 'find' in part, reset: false });
	}
	let text = $state('');
	let typing: ReturnType<typeof setTimeout> | undefined;
	onMount(() => {
		text = find;
		return () => {
			clearTimeout(typing);
			clearTimeout(retry);
			ask++;
			asking?.abort();
		};
	});
	function type(v: string) {
		text = v;
		clearTimeout(typing);
		typing = setTimeout(() => set({ find: v.trim() }), 250);
	}

	/** One change with all its payments and elements. */
	const whole = async (id: string) => (await p2<{ entries: Entry[] }>(`/views/activity?cmd=${encodeURIComponent(id)}`)).entries[0] ?? null;
	/** The payment whose history this is. */
	const about = $derived.by(() => {
		if (!txn) return null;
		const t = store.transactions.find((x) => x.id === txn);
		const it = entries[0]?.items.find((i) => i.txn_id === txn);
		return { name: t ? M.transactionDisplayName(t, store.merchantNames) : (it?.name ?? 'One payment'), sub: it ? [it.amount, it.date && day(it.date), it.account].filter(Boolean).join(' · ') : '' };
	});

	/** The key of each change's line, so a line stays itself when its run grows. */
	const keys = new Map<string, string>();
	const groups = $derived.by(() => {
		const out: { day: string; items: Entry[] }[] = [];
		for (const e of entries) {
			const d = isoDay(e.at);
			if (out.at(-1)?.day !== d) out.push({ day: d, items: [] });
			out.at(-1)!.items.push(e);
		}
		return out.map((g) => ({ day: g.day, lines: keepKeys(txn ? g.items.flatMap((e) => linesOf([e])) : linesOf(g.items), keys) }));
	});

	/** A wide screen has the list and, beside it, the change that is picked (the newest one at first). */
	let wide = $state(false);
	onMount(() => {
		const q = window.matchMedia?.('(min-width: 1200px)');
		if (!q) return;
		const set = () => (wide = q.matches);
		set();
		q.addEventListener('change', set);
		return () => q.removeEventListener('change', set);
	});
	let picked = $state('');
	const all = $derived(groups.flatMap((g) => g.lines.map((line) => ({ line, day: g.day }))));
	const beside = $derived(wide ? (all.find((x) => x.line.key === picked) ?? all[0]) : undefined);
	const history = (id: string) => set({ txn: id, find: '', show: '' });
	const undoId = (id: string) => { const e = entries.find((x) => x.cmd_id === id); if (e) void undo(e); };

	async function undo(e: Entry) {
		if (working) return;
		working = e.cmd_id;
		try {
			const id = await commandWithId('undo', { target: e.cmd_id });
			const said = e.is_undo ? 'The change is back.' : `Took back: ${e.title}.`;
			store.toast(said, 'credit', undefined, 'activity', () => void again(id));
			await Promise.all([store.refresh(true), load(undefined, true)]);
		} catch (err) {
			refused(err);
		} finally {
			working = '';
		}
	}
	async function again(id: string) {
		try {
			await commandWithId('undo', { target: id });
			await Promise.all([store.refresh(true), load(undefined, true)]);
		} catch (err) {
			refused(err);
		}
	}
	function refused(err: unknown) {
		console.error('undo', err);
		const e = err as P2Error;
		const why = store.offline || !(err instanceof P2Error)
			? 'Undo needs the server. Try again when it is there.'
			: e.code === 'conflict'
				? 'This changed again later. Undo the newer change first.'
				: `Not undone: ${e.message.replace(/\.$/, '')}.`;
		store.toast(why, 'debit', undefined, 'activity');
		void load(undefined, true);
	}
</script>

<main class="pw-page">
	<PageHeader title="Activity" />

	{#if about}
		<div class="about">
			<button type="button" onclick={() => openTransaction(txn)}><b>{about.name}</b>{#if about.sub}<span>{about.sub}</span>{/if}</button>
			<Button small kind="tonal" icon="close" label="Show every payment again" onclick={() => set({ txn: '' })}>All payments</Button>
		</div>
	{:else}
		<div class="head">
		<label class="find">
			<Icon name="search" size={17} />
			<span class="sr-only">Find a payment</span>
			<input type="search" placeholder="Find a payment" value={text} oninput={(e) => type(e.currentTarget.value)} />
		</label>
		<div class="tools">
			<Segment label="Whose changes" value={show} onpick={(v) => set({ show: v === 'all' ? '' : v })} options={[{ id: 'all', label: 'All' }, { id: 'mine', label: 'My changes' }, { id: 'auto', label: 'Automatic' }]} />
		</div>
		</div>
	{/if}

	{#if failed === 'first' && !entries.length}
		<EmptyState error title={store.offline ? 'The history needs the server' : 'The history did not load'} text={store.offline ? 'Your data is safe. This list shows again when the server answers.' : 'The server is busy. Your payments and changes are safe.'}>
			<Button onclick={() => load()}>Try again</Button>
		</EmptyState>
	{:else if !ready}
		{#if slow || tries}<Skeleton kind="rows" rows={6} />{/if}
		{#if tries}<p class="late" role="status">The server is busy. Trying again…</p>{/if}
	{:else if !entries.length}
		{#if find || txn}
			<EmptyState title="No change found" text={find ? `No payment with “${find}” in its name has a change here.` : 'This payment has no change yet.'}>
				<Button onclick={() => { text = ''; set({ find: '', txn: '', show: '' }); }}>Show all changes</Button>
			</EmptyState>
		{:else if show === 'mine'}
			<EmptyState title="You have changed nothing yet" text="Categories, notes and splits that you set show here." />
		{:else if show === 'auto'}
			<EmptyState title="Nothing automatic yet" text="Payments from a fetch, bills that were read and matched transfers show here." />
		{:else}
			<EmptyState title="Nothing has changed yet" text="Fetch a bank to start." />
		{/if}
	{:else}
		{#if failed === 'first'}<p class="late" role="alert">The list may be old: the server did not answer. <Button small onclick={() => load()}>Try again</Button></p>{/if}
		<div class="cols" class:wide>
		<div class="list">
		<div class="log" class:old={(loading || waiting) && slow} aria-busy={loading || waiting}>
			{#each groups as g (g.day)}
				<section>
					<h2>{dayLong(g.day)}</h2>
					<ul>
						{#each g.lines as l (l.key)}
							<EntryRow line={l} today={g.day} fresh={l.e.seq > seen} {working} single={!!txn} load={whole} onhistory={history} onundo={undoId} onpick={wide ? () => (picked = l.key) : undefined} picked={beside?.line.key === l.key} />
						{/each}
					</ul>
				</section>
			{/each}
		</div>
		{#if failed === 'older'}
			<p class="late" role="alert">Older changes did not load. <Button small onclick={older}>Try again</Button></p>
		{:else if more}
			<div bind:this={sentinel} class="end">{#if slow}Loading older changes…{/if}</div>
		{:else}
			<p class="end">This is the start of your history{#if entries.length}, {day(isoDay(entries[entries.length - 1].at))}{/if}.</p>
		{/if}
		</div>
		{#if beside}
			<aside aria-label="The change">
				<p class="when">{dayLong(beside.day)}</p>
				{#key beside.line.key + beside.line.e.cmd_id}<EntryRow line={beside.line} today={beside.day} {working} single={!!txn} load={whole} onhistory={history} onundo={undoId} detail />{/key}
			</aside>
		{/if}
		</div>
	{/if}
</main>

<style>
	.find { display: flex; align-items: center; gap: 10px; height: 48px; padding: 0 16px; border-radius: var(--r-lg); background: var(--surface); color: var(--dim-2); }
	.find:focus-within { outline: 2px solid var(--focus); }
	.find input { flex: 1; min-width: 0; height: 100%; border: 0; outline: 0; background: none; color: var(--fg); font: 500 16px var(--sans); }
	.find input::placeholder { color: var(--dim-2); }
	.about { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
	.about button:first-child { display: grid; gap: 2px; min-width: 0; min-height: 44px; align-content: center; text-align: left; color: var(--fg); }
	.about b { font-size: 16px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.about span { color: var(--dim-2); font-size: 13px; }
	.tools { display: flex; flex-wrap: wrap; gap: 8px 12px; align-items: center; }
	.head { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 16px; }
	.head .find { flex: 1 1 280px; }
	.list { display: grid; grid-template-columns: minmax(0, 1fr); gap: 16px; min-width: 0; }
	.cols.wide { display: grid; grid-template-columns: minmax(0, 1.35fr) minmax(380px, 1fr); gap: 24px; align-items: start; }
	aside { position: sticky; top: 20px; max-height: calc(100dvh - 40px); overflow-y: auto; padding: 20px; border-radius: var(--r-xl); background: var(--surface); }
	.when { margin: 0 0 10px; padding: 0 4px; font-size: 14px; font-weight: 600; color: var(--dim-2); }
	.log { display: grid; gap: 20px; transition: opacity var(--t-mid) var(--ease-out); }
	.log.old { opacity: 0.5; }
	h2 { position: sticky; top: 0; z-index: var(--z-sticky); margin: 0; padding: 8px 12px 10px; background: var(--bg); font-size: 14px; font-weight: 600; color: var(--dim-2); }
	ul { list-style: none; margin: 0; padding: 6px; display: grid; gap: 2px; grid-template-columns: minmax(0, 1fr); border-radius: var(--r-xl); background: var(--surface); }
	.late { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; margin: 0; color: var(--dim-1); font-size: 14px; }
	.end { min-height: 20px; margin: 0; color: var(--dim-2); font-size: 13px; text-align: center; }
</style>
