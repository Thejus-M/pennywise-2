<script lang="ts">
	// Activity: every saved change to a payment, newest first. Nothing here is deleted: the log is read
	// from the vault's command log and history. An undo is its own line and can be taken back too.
	// What the bank said has no undo (the server decides, `can_undo`).
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { onMount, untrack } from 'svelte';
	import { store } from '#lib/store.svelte.ts';
	import { p2, P2Error, commandWithId } from '#lib/p2/client.ts';
	import { day, dayLong, isoDay, time } from '#lib/format.ts';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';

	type Change = { label: string; from: string | null; to: string | null; text: string | null };
	type Item = { txn_id: string; name: string; amount: string; date: string; account: string; changes: Change[] };
	type Entry = {
		cmd_id: string; seq: number; at: string; name: string; title: string; items: Item[]; more: number;
		undone: boolean; undone_at: string | null; is_undo: boolean; can_undo: boolean; changed_later: boolean; source: string;
	};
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
	let loading = $state(false);
	let slow = $state(false);
	let more = $state(false);
	let failed = $state<'' | 'first' | 'older'>('');
	let working = $state('');
	let sentinel = $state<HTMLElement>();
	let ask = 0;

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
		loading = true;
		const wait = setTimeout(() => (slow = mine === ask), 300);
		const limit = keep ? Math.min(200, Math.max(PAGE, entries.length + 1)) : PAGE;
		try {
			const r = await p2<{ entries: Entry[] }>(path(limit, before));
			if (mine !== ask) return;
			if (before) entries = [...entries, ...r.entries];
			else if (keep && entries.length >= limit) {
				// More rows are open than one answer holds: renew the top, keep the rest.
				const got = new Set(r.entries.map((e) => e.cmd_id));
				entries = [...r.entries, ...entries.filter((e) => !got.has(e.cmd_id))];
			} else entries = r.entries;
			if (!keep || r.entries.length < limit) more = r.entries.length === limit;
			failed = '';
			ready = true;
		} catch (e) {
			if (mine !== ask) return;
			console.error('activity', e);
			failed = before ? 'older' : 'first';
		} finally {
			clearTimeout(wait);
			if (mine === ask) loading = slow = false;
		}
	}
	// A new filter in the address: the old rows fade until the new ones are here.
	$effect(() => {
		void [show, txn, find];
		untrack(() => load());
	});
	$effect(() => {
		if (!sentinel) return;
		const io = new IntersectionObserver((hit) => hit[0].isIntersecting && older(), { rootMargin: '600px 0px' });
		io.observe(sentinel);
		return () => io.disconnect();
	});
	const older = () => {
		if (more && !loading && entries.length) void load(entries[entries.length - 1].seq);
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
		return () => clearTimeout(typing);
	});
	function type(v: string) {
		text = v;
		clearTimeout(typing);
		typing = setTimeout(() => set({ find: v.trim() }), 250);
	}

	const groups = $derived.by(() => {
		const out: { day: string; items: Entry[] }[] = [];
		for (const e of entries) {
			const d = isoDay(e.at);
			if (out.at(-1)?.day !== d) out.push({ day: d, items: [] });
			out.at(-1)!.items.push(e);
		}
		return out;
	});

	function open(id: string) {
		store.clearFilters();
		store.openId = id;
		void goto('/transactions');
	}
	const act = (e: Entry) => (e.is_undo ? (e.title.startsWith('Put again') ? 'Undo' : 'Bring it back') : 'Undo');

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

<main class="pw-page read">
	<PageHeader title="Activity" lead="Every change to your payments. Nothing is lost: an undo is a new line, and you can take it back.">
		{#snippet actions()}
			<label class="find">
				<span class="sr-only">Find a payment</span>
				<input type="search" placeholder="Find a payment" value={text} oninput={(e) => type(e.currentTarget.value)} />
			</label>
		{/snippet}
	</PageHeader>

	<div class="tools">
		<Segment label="Whose changes" value={show} onpick={(v) => set({ show: v === 'all' ? '' : v })} options={[{ id: 'all', label: 'All' }, { id: 'mine', label: 'My changes' }, { id: 'auto', label: 'Automatic' }]} />
		{#if txn}<Button small kind="tonal" icon="close" label="Show every payment again" onclick={() => set({ txn: '' })}>One payment</Button>{/if}
	</div>

	{#if failed === 'first' && !entries.length}
		<EmptyState error title={store.offline ? 'The history needs the server' : 'The history did not load'} text="Your changes are safe. Only this list is missing.">
			<Button onclick={() => load()}>Try again</Button>
		</EmptyState>
	{:else if !ready}
		{#if slow}<Skeleton kind="rows" rows={6} />{/if}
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
		<div class="log" class:old={loading && slow} aria-busy={loading}>
			{#each groups as g (g.day)}
				<section>
					<h2>{dayLong(g.day)}</h2>
					<ul>
						{#each g.items as e (e.cmd_id)}
							<li class:undone={e.undone}>
								<time datetime={e.at}>{time(e.at)}</time>
								<div class="what">
									<p class="head"><b>{e.title}</b> <span class="src">{e.source}</span></p>
									{#each e.items as it (it.txn_id)}
										<div class="item">
											<button type="button" class="pay" onclick={() => open(it.txn_id)} title="Open this payment">
												<span class="pname">{it.name}</span>
												{#if it.amount}<span class="num">{it.amount}</span>{/if}
												<span class="meta">{[it.date && day(it.date), it.account].filter(Boolean).join(' · ')}</span>
											</button>
											{#if it.changes.length}
												<dl>
													{#each it.changes as c, k (k)}
														<div>
															<dt>{c.label}</dt>
															<dd>{#if c.from !== null && c.to !== null}<s>{c.from}</s><span class="sr-only"> is now </span><svg viewBox="0 0 16 10" aria-hidden="true"><path d="M1 5h13M10 1l4 4-4 4" /></svg><span>{c.to}</span>{:else}<span>{c.text}</span>{/if}</dd>
														</div>
													{/each}
												</dl>
											{/if}
										</div>
									{/each}
									{#if e.more > 0}<p class="note">and {e.more} more payment{e.more === 1 ? '' : 's'}</p>{/if}
									{#if e.undone_at}<p class="note">Taken back {isoDay(e.undone_at) === g.day ? `at ${time(e.undone_at)}` : `on ${day(isoDay(e.undone_at))}`}</p>
									{:else if e.changed_later}<p class="note">Changed again later. Undo the newer change first.</p>{/if}
								</div>
								{#if e.can_undo && !e.changed_later}
									<Button small kind="quiet" busy={working === e.cmd_id} disabled={!!working && working !== e.cmd_id} label={`${act(e)}: ${e.title}${e.items[0] ? ', ' + e.items[0].name : ''}`} onclick={() => undo(e)}>{working === e.cmd_id ? 'Working…' : act(e)}</Button>
								{/if}
							</li>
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
	{/if}
</main>

<style>
	.find input {
		width: 220px;
		height: var(--ctl);
		padding: 0 12px;
		border: 0;
		border-radius: var(--r-md);
		background: var(--chip);
		color: var(--fg);
		font: 500 14px var(--sans);
	}
	.find input::placeholder { color: var(--dim-2); }
	.tools { display: flex; flex-wrap: wrap; gap: 8px 12px; align-items: center; }
	.log { display: grid; gap: 20px; transition: opacity var(--t-mid) var(--ease-out); }
	.log.old { opacity: 0.5; }
	h2 {
		position: sticky;
		top: 0;
		z-index: var(--z-sticky);
		margin: 0;
		padding: 8px 0;
		background: var(--bg);
		font-size: 13px;
		font-weight: 600;
		color: var(--dim-2);
	}
	ul { list-style: none; margin: 0; padding: 0; }
	li {
		display: grid;
		grid-template-columns: 48px minmax(0, 1fr) auto;
		gap: 4px 12px;
		align-items: start;
		padding: 12px 0;
		border-top: 1px solid var(--sep);
	}
	li > :global(.b) { margin-top: -4px; justify-self: end; }
	time {
		font-size: 13px;
		line-height: 20px;
		font-variant-numeric: tabular-nums;
		color: var(--dim-2);
	}
	.what { display: grid; gap: 6px; min-width: 0; }
	p { margin: 0; }
	.head { font-size: 14px; line-height: 20px; }
	.head b { font-weight: 650; }
	.src { color: var(--dim-2); font-size: 13px; margin-left: 6px; }
	.item { display: grid; gap: 2px; min-width: 0; }
	.pay {
		justify-self: start;
		max-width: 100%;
		display: flex;
		flex-wrap: wrap;
		align-items: baseline;
		gap: 0 10px;
		min-height: 28px;
		padding: 3px 8px;
		margin-left: -8px;
		border-radius: var(--r-sm);
		text-align: left;
		font-size: 14px;
		color: var(--fg);
	}
	.pname { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.meta { color: var(--dim-2); font-size: 13px; }
	@media (hover: hover) { .pay:hover { background: var(--fill-hover); } }
	dl { margin: 0; display: grid; gap: 2px; }
	dl div { display: grid; grid-template-columns: 88px minmax(0, 1fr); gap: 10px; font-size: 13px; line-height: 20px; }
	dt { color: var(--dim-2); overflow-wrap: anywhere; }
	dd { margin: 0; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; }
	s { color: var(--dim-2); text-decoration-thickness: 1px; }
	dd svg { width: 14px; height: 9px; margin: 0 7px; fill: none; stroke: var(--dim-2); stroke-width: 1.5; }
	.note { color: var(--dim-2); font-size: 13px; }
	li.undone .head b, li.undone dd span { text-decoration: line-through; text-decoration-thickness: 1px; color: var(--dim-2); }
	.late { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; color: var(--dim-1); font-size: 14px; }
	.end { min-height: 20px; color: var(--dim-2); font-size: 13px; text-align: center; }
	@media (min-width: 600px) { li { grid-template-columns: 48px minmax(0, 1fr) 104px; } }
	@media (min-width: 1100px) {
		.item { grid-template-columns: minmax(0, 5fr) minmax(0, 6fr); gap: 16px; align-items: start; }
		.item dl { padding-top: 4px; }
	}
	@media (pointer: coarse) { .pay { min-height: 44px; align-items: center; align-content: center; } }
	@media (max-width: 599px) {
		.find, .find input { width: 100%; }
		.find { flex: 1 1 100%; }
		:global(.pw-page .acts:has(.find)) { flex: 1 1 100%; }
		li { grid-template-columns: minmax(0, 1fr) auto; }
		time { grid-column: 2; grid-row: 1; }
		.what { grid-column: 1 / -1; grid-row: 1; padding-right: 0; }
		.head { padding-right: 52px; }
		li > :global(.b) { grid-column: 1 / -1; justify-self: end; margin-top: -4px; }
	}
</style>
