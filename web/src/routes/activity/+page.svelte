<script lang="ts">
	// Activity: every saved change to a payment, newest first. Nothing here is deleted: the log is read
	// from the vault's command log and history. An undo is its own line, and the line it undid is struck.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import { store } from '#lib/store.svelte.ts';
	import { p2, command } from '#lib/p2/client.ts';
	import Header from '#lib/sections/Header.svelte';
	import { press } from '#lib/motion.ts';

	type Entry = { cmd_id: string; seq: number; at: string; client: string; name: string; lines: string[]; txn_id: string | null; undone: boolean; is_undo: boolean };
	let entries = $state<Entry[]>([]);
	let loading = $state(true);
	let more = $state(true);
	let error = $state('');

	async function load(before?: number) {
		loading = true;
		try {
			const r = await p2<{ entries: Entry[] }>(`/api/v1/views/activity?limit=50${before ? `&before=${before}` : ''}`);
			entries = before ? [...entries, ...r.entries] : r.entries;
			more = r.entries.length === 50;
			error = '';
		} catch (e) {
			error = store.offline ? 'Offline: the activity log needs the server.' : (e as Error).message;
		} finally {
			loading = false;
		}
	}
	onMount(() => load());

	const txnOf = (id: string | null) => (id ? store.transactions.find((t: any) => t.id === id) : null);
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
	{#if error}<p class="err">{error}</p>{/if}
	{#each groups as g (g.day)}
		<section class="day">
			<h2>{dayLabel(g.day)}</h2>
			<ul>
				{#each g.items as e (e.cmd_id)}
					{@const t = txnOf(e.txn_id)}
					<li class:undone={e.undone} class:isundo={e.is_undo}>
						<span class="when">{time(e.at)}</span>
						<span class="what">
							{#if t}<b>{t.name || t.text}</b>{/if}
							{#each e.lines as l (l)}<span class="line">{l}</span>{/each}
							{#if e.is_undo}<span class="line dim">Took back an earlier change</span>{/if}
							{#if e.undone}<span class="line dim">Undone later</span>{/if}
						</span>
						{#if !e.undone && !e.is_undo}<button class="link" use:press onclick={() => undo(e)}>Undo</button>{/if}
					</li>
				{/each}
			</ul>
		</section>
	{:else}
		{#if !loading && !error}<p class="empty">No changes yet.</p>{/if}
	{/each}
	{#if more && entries.length}<button class="btn" use:press disabled={loading} onclick={() => load(entries[entries.length - 1].seq)}>{loading ? 'Loading…' : 'Older changes'}</button>{/if}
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
	.err,
	.empty {
		color: var(--dim-1);
	}
</style>
