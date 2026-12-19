<script lang="ts">
	// Activity: every saved change to a payment, newest first. Nothing here is deleted: the log is read
	// from the vault's command log and history. An undo is its own line, and the line it undid is struck.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import { store } from '#lib/store.svelte.ts';
	import { p2, command } from '#lib/p2/client.ts';
	import Header from '#lib/sections/Header.svelte';
	import { press } from '#lib/motion.ts';

	type Change = { label: string; from: string | null; to: string | null; text: string | null };
	type Item = { txn_id: string; name: string; amount: string; date: string; account: string; changes: Change[] };
	type Entry = { cmd_id: string; seq: number; at: string; client: string; name: string; title: string; items: Item[]; more: number; txn_id: string | null; undone: boolean; is_undo: boolean; manual: boolean };
	let entries = $state<Entry[]>([]);
	let loading = $state(true);
	let first = $state(true);
	let sentinel = $state<HTMLElement>();
	let more = $state(true);
	let error = $state('');
	let kind = $state<'all' | 'manual' | 'auto'>('all');
	function pick(k: typeof kind) {
		kind = k;
		entries = [];
		first = true;
		more = true;
		load();
	}

	async function load(before?: number) {
		loading = true;
		try {
			const r = await p2<{ entries: Entry[] }>(`/views/activity?limit=50&kind=${kind}${before ? `&before=${before}` : ''}`);
			entries = before ? [...entries, ...r.entries] : r.entries;
			more = r.entries.length === 50;
			error = '';
		} catch (e) {
			error = store.offline ? 'Offline: the activity log needs the server.' : (e as Error).message;
		} finally {
			loading = false;
			first = false;
		}
	}
	onMount(() => load());
	// Lazy load: the next 50 come when the end of the list is near.
	$effect(() => {
		if (!sentinel) return;
		const io = new IntersectionObserver(
			(hit) => {
				if (hit[0].isIntersecting && more && !loading && entries.length) load(entries[entries.length - 1].seq);
			},
			{ rootMargin: '400px 0px' }
		);
		io.observe(sentinel);
		return () => io.disconnect();
	});

	const dateLabel = (d: string) => new Date(d + 'T12:00:00').toLocaleDateString([], { day: 'numeric', month: 'short' });
	const day = (at: string) => at.slice(0, 10);
	const time = (at: string) => new Date(at).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
	const dayLabel = (d: string) => new Date(d + 'T12:00:00').toLocaleDateString([], { weekday: 'long', day: 'numeric', month: 'short' });
	const groups = $derived.by(() => {
		const out: { day: string; items: Entry[] }[] = [];
		for (const e of entries) {
			const d = day(e.at);
			if (!out.length || out[out.length - 1].day !== d) out.push({ day: d, items: [] });
			out[out.length - 1].items.push(e);
		}
		return out;
	});
	async function undo(e: Entry) {
		try {
			await command('undo', { target: e.cmd_id });
			store.toast('Undone.', 'credit');
			await store.refresh(true);
			await load();
		} catch (err) {
			store.toast(`Could not undo: ${(err as Error).message}`, 'debit');
		}
	}
</script>

<svelte:head><title>Activity · pennywise</title></svelte:head>

<main class="page" class:wide={store.wide}>
	{#if !store.wide}<Header back />{/if}
	<header class="top">
		<h1>Activity</h1>
		<p class="lead">Every change saved to your payments. Nothing is removed: an undo adds a line.</p>
	</header>
	<div class="seg" role="tablist" aria-label="Filter">
		{#each [['all', 'All'], ['manual', 'My changes'], ['auto', 'Automatic']] as [k, label] (k)}
			<button role="tab" aria-selected={kind === k} class:on={kind === k} use:press onclick={() => pick(k as typeof kind)}>{label}</button>
		{/each}
	</div>
	{#if error}<p class="err">{error}</p>{/if}
	{#if first && loading}
		<div class="sk" role="status" aria-live="polite" aria-label="Loading activity">
			{#each [0, 1, 2, 3, 4, 5] as i (i)}
				<div class="skrow" style="--i:{i}">
					<span class="skbar t"></span>
					<span class="sktext"><span class="skbar w1"></span><span class="skbar w2"></span></span>
				</div>
			{/each}
			<p class="skhint">Reading your history…</p>
		</div>
	{/if}
	{#each groups as g (g.day)}
		<section class="day">
			<h2>{dayLabel(g.day)}</h2>
			<ul>
				{#each g.items as e (e.cmd_id)}
					<li class:undone={e.undone} class:isundo={e.is_undo}>
						<span class="when">{time(e.at)}</span>
						<span class="what">
							<span class="head"><b>{e.title}</b><span class="src">{e.manual ? 'You' : 'Automatic'}</span></span>
							{#each e.items as it (it.txn_id)}
								<span class="pay">
									<span class="pname">{it.name}</span>
									{#if it.amount}<span class="pamt">{it.amount}</span>{/if}
									<span class="pmeta">{[it.date && dateLabel(it.date), it.account].filter(Boolean).join(' · ')}</span>
								</span>
								{#each it.changes as c, k (k)}
									<span class="chg">
										<span class="lab">{c.label}</span>
										{#if c.from !== null && c.to !== null}
											<span class="from">{c.from}</span><span class="arrow" aria-hidden="true">→</span><span class="to">{c.to}</span>
										{:else}<span class="to">{c.text}</span>{/if}
									</span>
								{/each}
							{/each}
							{#if e.more > 0}<span class="line dim">and {e.more} more payment{e.more === 1 ? '' : 's'}</span>{/if}
							{#if e.undone}<span class="line dim">Undone later</span>{/if}
						</span>
						{#if !e.undone && !e.is_undo}<button class="link" use:press onclick={() => undo(e)}>Undo</button>{/if}
					</li>
				{/each}
			</ul>
		</section>
	{:else}
		{#if !loading && !error}<p class="empty">{kind === 'all' ? 'No changes yet.' : 'Nothing here yet. Try another filter.'}</p>{/if}
	{/each}
	{#if entries.length}
		{#if loading}
			<div class="skrow more" role="status" aria-label="Loading older changes"><span class="skbar t"></span><span class="sktext"><span class="skbar w1"></span><span class="skbar w2"></span></span></div>
		{:else if more}
			<div bind:this={sentinel} class="sentinel"></div>
			<button class="btn" use:press onclick={() => load(entries[entries.length - 1].seq)}>Older changes</button>
		{:else}
			<p class="end">That is everything.</p>
		{/if}
	{/if}
</main>

<style>
	.page {
		padding: 16px 16px 24px;
		max-width: 760px;
		margin: 0 auto;
	}
	.page.wide {
		padding: 28px;
	}
	h1 {
		margin: 0;
	}
	.lead {
		color: var(--dim-1);
		margin: 4px 0 18px;
	}
	.seg {
		display: flex;
		gap: 6px;
		margin-bottom: 8px;
	}
	.seg button {
		min-height: 36px;
		padding: 0 14px;
		border-radius: 999px;
		background: var(--surface);
		font-size: 13px;
	}
	.seg button.on {
		background: var(--accent);
		color: var(--on-accent, #fff);
	}
	.day h2 {
		font-size: 13px;
		font-weight: 600;
		color: var(--dim-2);
		margin: 18px 0 6px;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 6px;
	}
	li {
		display: grid;
		grid-template-columns: 54px 1fr auto;
		gap: 10px;
		align-items: start;
		padding: 10px 12px;
		border-radius: var(--r-md);
		background: var(--surface);
	}
	.when {
		font-family: var(--mono);
		font-size: 12px;
		color: var(--dim-2);
		padding-top: 2px;
	}
	.what {
		display: grid;
		gap: 2px;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.line {
		font-size: 14px;
	}
	.dim {
		color: var(--dim-2);
		font-size: 12px;
	}
	.head {
		display: flex;
		gap: 8px;
		align-items: baseline;
		flex-wrap: wrap;
	}
	.src {
		font-size: 11px;
		color: var(--dim-2);
		border: 1px solid var(--line, #ffffff1f);
		border-radius: 999px;
		padding: 0 7px;
	}
	.pay {
		display: flex;
		flex-wrap: wrap;
		gap: 2px 8px;
		align-items: baseline;
		margin-top: 8px;
	}
	.pname {
		font-weight: 600;
		font-size: 14px;
	}
	.pamt {
		font-family: var(--mono);
		font-size: 13px;
	}
	.pmeta {
		color: var(--dim-2);
		font-size: 12px;
	}
	.chg {
		display: flex;
		flex-wrap: wrap;
		gap: 2px 8px;
		align-items: baseline;
		font-size: 14px;
		padding-left: 10px;
		border-left: 2px solid var(--line, #ffffff1f);
	}
	.lab {
		color: var(--dim-2);
		font-size: 12px;
		min-width: 64px;
	}
	.from {
		color: var(--dim-2);
		text-decoration: line-through;
	}
	.arrow {
		color: var(--dim-2);
	}
	.to {
		font-weight: 500;
	}
	li.undone .what {
		opacity: 0.55;
	}
	li.undone .line:not(.dim) {
		text-decoration: line-through;
	}
	.link {
		min-height: 36px;
		padding: 0 8px;
		color: var(--accent-text, var(--accent));
		font-size: 13px;
		font-weight: 600;
	}
	.sk {
		display: grid;
		gap: 6px;
		margin-top: 18px;
	}
	.skrow {
		display: grid;
		grid-template-columns: 54px 1fr;
		gap: 10px;
		padding: 12px;
		border-radius: var(--r-md);
		background: var(--surface);
	}
	.sktext {
		display: grid;
		gap: 8px;
	}
	.skbar {
		display: block;
		height: 12px;
		border-radius: 6px;
		background: linear-gradient(90deg, var(--line, #ffffff14) 25%, var(--surface-2, #ffffff22) 50%, var(--line, #ffffff14) 75%);
		background-size: 200% 100%;
	}
	.skbar.t {
		width: 40px;
	}
	.skbar.w1 {
		width: 70%;
	}
	.skbar.w2 {
		width: 45%;
	}
	.skhint {
		text-align: center;
		color: var(--dim-2);
		font-size: 13px;
		margin: 8px 0 0;
	}
	.skrow.more {
		margin-top: 6px;
	}
	.sentinel {
		height: 1px;
	}
	.end {
		text-align: center;
		color: var(--dim-2);
		font-size: 13px;
		margin: 18px 0 0;
	}
	@media (prefers-reduced-motion: no-preference) {
		.skbar {
			animation: sk-shimmer 1.4s linear infinite;
			animation-delay: calc(var(--i, 0) * 90ms);
		}
		@keyframes sk-shimmer {
			to {
				background-position: -200% 0;
			}
		}
	}
	.err,
	.empty {
		color: var(--dim-1);
	}
</style>
