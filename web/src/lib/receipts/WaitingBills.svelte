<script lang="ts">
	// Bills that wait for the server, on this device. Each one is read here for a first look: the shop, the
	// day, the total and the payment that has this amount. The server reads it again; nothing is saved
	// from here but the payment that the user picks.
	import { onDestroy, untrack } from 'svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import * as device from '#lib/device.ts';
	import { isPdf } from '#lib/pdf.ts';
	import { isoDay, rupees } from '#lib/format.ts';
	import { guess, type Guess } from '#lib/read/guess.ts';
	import { canRead, hasModels, readHere } from '#lib/read/here.ts';
	import Button from '#lib/ui/Button.svelte';
	import Icon from '#lib/ui/Icon.svelte';

	type Row = { state: 'wait' | 'read' | 'done' | 'none'; name: string; pdf: boolean; link: string; first: Guess | null };
	let rows = $state<Record<string, Row>>({});
	let models = $state(true);
	let sure = $state('');
	let on = true;
	onDestroy(() => (on = false));

	const bad = $derived(store.outbox.filter((x) => x.error).length);
	const txn = (id: string | null | undefined) => (id ? store.transactions.find((t: any) => t.id === id) : null); // eslint-disable-line @typescript-eslint/no-explicit-any
	const name = (t: any) => M.transactionDisplayName(t, store.merchantNames); // eslint-disable-line @typescript-eslint/no-explicit-any
	const say = (g: Guess | null) => (g ? [g.date && M.formatDate(g.date), g.total != null && rupees(g.total)].filter(Boolean).join(' · ') : '');

	let busy = false;
	async function look() {
		if (busy) return;
		busy = true;
		try {
			models = await hasModels();
			for (let x = next(); x && on; x = next()) await one(x);
		} finally {
			busy = false;
		}
	}
	const next = () => store.outbox.find((x) => !rows[x.id])?.id;
	async function one(id: string) {
		const p = await device.outOf(id);
		if (!p) return void (rows[id] = { state: 'none', name: 'Photo', pdf: false, link: '', first: null });
		const row: Row = { state: 'read', name: p.file.name, pdf: isPdf(p.file), link: p.about.linkTo ?? '', first: null };
		rows[id] = row;
		try {
			const kept = await device.getFirst(id);
			let first: Guess | null = null;
			const lines: string[] | null = kept ? JSON.parse(kept) : await readHere(p.file);
			if (lines?.length) {
				const paid = store.transactions.filter((t: any) => t.amount < 0 && !store.receiptsByTxn[t.id]?.length).map((t: any) => ({ id: t.id, date: t.date, amount: t.amount, name: name(t) })); // eslint-disable-line @typescript-eslint/no-explicit-any
				first = guess(lines, isoDay(new Date(p.file.lastModified || Date.now()).toISOString()), paid);
				// Sent meanwhile: then nothing of it stays here.
				if (!kept && store.outbox.some((x) => x.id === id)) await device.setFirst(id, JSON.stringify(lines));
			}
			rows[id] = { ...row, state: first && (first.total != null || first.shop || first.date) ? 'done' : 'none', first };
		} catch {
			rows[id] = { ...row, state: 'none' };
		}
	}
	$effect(() => {
		void store.outbox;
		untrack(() => void look());
	});
	async function link(id: string, to: string) {
		if ((await store.linkWaiting(id, to)) && rows[id]) rows[id].link = to;
	}
</script>

<section class="waits" aria-label="Bills that wait">
	<header>
		<Icon name="clock" size={18} />
		<div>
			<b>{store.outbox.length} {store.outbox.length === 1 ? 'bill waits' : 'bills wait'} on this device</b>
			<p>{bad ? 'The server did not take all of them.' : 'They go to the server by themselves when it answers.'}</p>
		</div>
		<Button onclick={() => void store.sendOutbox(true)}>Send now</Button>
	</header>
	<ul>
		{#each store.outbox as x (x.id)}
			{@const r = rows[x.id]}
			{@const t = txn(r?.link || r?.first?.payment)}
			<li>
				<div class="top">
					<span class="what"><b>{r?.first?.shop ?? r?.name ?? 'Photo'}</b>
						{#if x.error}<small class="bad">{x.error}</small>
						{:else if r?.state === 'read'}<small role="status">Reading it here…</small>
						{:else if say(r?.first ?? null)}<small>{say(r!.first)} · <i>first look, not checked</i></small>{/if}
					</span>
					<button class="quiet" class:sure={sure === x.id} onclick={() => { if (sure !== x.id) return void (sure = x.id); sure = ''; void store.dropWaiting(x.id); }}>{sure === x.id ? 'Yes, delete it' : 'Remove'}</button>
				</div>
				{#if t}
					<div class="pay" class:linked={!!r?.link}>
						<span><small>{r?.link ? 'Goes to this payment' : 'Fits this payment'}</small><b>{name(t)}</b> <span class="amt">{M.formatAmount(t)}</span> <small>{M.formatDate(t.date)}</small></span>
						{#if r?.link}<Button kind="quiet" onclick={() => link(x.id, '')}>Take off</Button>{:else}<Button onclick={() => link(x.id, t.id)}><Icon name="link" size={16} /> Link</Button>{/if}
					</div>
				{/if}
			</li>
		{/each}
	</ul>
	{#if !models && canRead() && Object.values(rows).some((r) => r.state === 'none')}
		<p class="tip">This device can read photos too. Turn on <a href="/settings/app#read-here">Read bills on this device</a> while the server answers.</p>
	{/if}
</section>

<style>
	.waits { display: grid; gap: 4px; padding: 12px 14px; border-radius: var(--radius-card); background: var(--surface); font-size: 13px; color: var(--dim-2); }
	header { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 12px; }
	header > div { flex: 1 1 180px; }
	b { color: var(--fg); font-size: 14px; }
	p { margin: 2px 0 0; }
	ul { list-style: none; margin: 0; padding: 0; }
	li { display: grid; gap: 8px; padding: 10px 0; border-top: 1px solid var(--hairline); }
	.top, .pay { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
	.what { min-width: 0; display: grid; gap: 2px; }
	.what b { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	small { font-size: 13px; }
	i { font-style: normal; opacity: 0.8; }
	.bad { color: var(--debit); }
	.pay { padding: 8px 10px; border-radius: var(--radius); background: var(--raised); }
	.pay > span { min-width: 0; overflow-wrap: anywhere; }
	.pay small:first-child { display: block; }
	.amt { color: var(--fg); font-variant-numeric: tabular-nums; }
	.quiet { flex: none; min-height: 44px; padding: 0 6px; border: 0; background: none; color: var(--dim-2); font: inherit; cursor: pointer; }
	.quiet.sure { color: var(--debit); }
</style>
