<!-- People I split payments with: who owes me what, and "Paid back". -->
<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import { app } from '#lib/session.svelte.ts';
	import { buzz } from '#lib/haptics.ts';
	import { ledger, run } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { dayLabel } from '#lib/dates.ts';
	import Sheet from '#lib/Sheet.svelte';
	import { personInitials, splitColor } from '#lib/split/maths.ts';

	type Share = { id: string; txn_id: string; booked_on: string; text: string; paid_minor: number; amount_minor: number; settled_at: string | null };
	type Person = { id: string; name: string; owes_minor: number; shares: Share[] };
	type Credit = { id: string; booked_on: string; amount_minor: number; payee: string | null; text: string };

	let people = $state<Person[] | null>(null);
	let error = $state('');
	let openId = $state<string | null>(null);
	let settling = $state<{ p: Person; s: Share } | null>(null);
	let credits = $state<Credit[]>([]);

	const total = $derived((people ?? []).reduce((a, p) => a + p.owes_minor, 0));

	async function load() {
		try {
			people = (await api<{ people: Person[] }>('/views/people')).people;
		} catch (e) {
			error = message(e);
		}
	}
	$effect(() => {
		void ledger.seq;
		if (!app.locked) load();
	});

	async function startSettle(p: Person, s: Share) {
		buzz('tap');
		settling = { p, s };
		credits = [];
		try {
			const r = await api<{ txns: Credit[] }>(`/views/txns?dir=in&from=${s.booked_on}&limit=30`, { quiet: true });
			// Money in near their part first.
			credits = r.txns.sort((a, b) => Math.abs(a.amount_minor - s.amount_minor) - Math.abs(b.amount_minor - s.amount_minor)).slice(0, 8);
		} catch {
			credits = [];
		}
	}
	async function settle(txnId: string | null) {
		if (!settling) return;
		const { p, s } = settling;
		await run('split.settle', { id: s.id, ...(txnId ? { txn_id: txnId } : {}) }, `${p.name} paid back ${inr(s.amount_minor)}`);
		buzz('select');
		settling = null;
	}
	async function unsettle(p: Person, s: Share) {
		await run('split.unsettle', { id: s.id }, `${p.name}: not paid back`);
	}
	function openTxn(id: string) {
		ledger.openTxn = id;
	}
</script>

<svelte:head><title>People · Pennywise</title></svelte:head>

<h1>People</h1>
{#if error}<p class="err">{error}</p>{/if}
{#if people === null}
	<p class="muted">Loading…</p>
{:else if !people.length}
	<section class="card empty">
		<p>Nobody yet. Open a payment you made and tap <strong>Split with people</strong>.</p>
	</section>
{:else}
	<p class="lead">
		{#if total > 0}People owe you <strong class="num">{inr(total)}</strong>{:else}Everyone has paid you back.{/if}
	</p>
	<section class="card">
		<ul class="list">
			{#each people as p (p.id)}
				<li>
					<button class="row-btn" aria-expanded={openId === p.id} onclick={() => ((openId = openId === p.id ? null : p.id), buzz('tap'))}>
						<span class="av" style:background={splitColor(p.name, (people ?? []).map((x) => x.name))}>{personInitials(p.name)}</span>
						<span class="main"><span class="name">{p.name}</span><span class="muted small">{p.shares.length} split{p.shares.length === 1 ? '' : 's'}</span></span>
						<span class="num" class:owes={p.owes_minor > 0}>{p.owes_minor > 0 ? inr(p.owes_minor) : 'Settled'}</span>
					</button>
					{#if openId === p.id}
						<ul class="shares">
							{#each p.shares as s (s.id)}
								<li class:done={!!s.settled_at}>
									<button class="txt" onclick={() => openTxn(s.txn_id)}>
										<span>{s.text}</span>
										<span class="muted small">{dayLabel(s.booked_on)} · you paid {inr(s.paid_minor)}</span>
									</button>
									<span class="num">{inr(s.amount_minor)}</span>
									{#if s.settled_at}
										<button class="small-btn" onclick={() => unsettle(p, s)}>✓ Paid</button>
									{:else}
										<button class="small-btn primary" onclick={() => startSettle(p, s)}>Paid back</button>
									{/if}
								</li>
							{/each}
						</ul>
					{/if}
				</li>
			{/each}
		</ul>
	</section>
{/if}

{#if settling}
	<Sheet title="{settling.p.name} paid back {inr(settling.s.amount_minor)}" onclose={() => (settling = null)}>
		<div class="stack">
			<p class="muted small">Pick the payment they sent, so it does not count as income. Or mark it paid in cash.</p>
			{#each credits as c (c.id)}
				<button class="credit" onclick={() => settle(c.id)}>
					<span><strong>{c.payee ?? c.text}</strong><span class="muted small">{dayLabel(c.booked_on)}</span></span>
					<span class="num in">{inr(c.amount_minor)}</span>
				</button>
			{/each}
			<button onclick={() => settle(null)}>Paid in cash or another way</button>
		</div>
	</Sheet>
{/if}

<style>
	.lead {
		font-size: var(--t-lg);
		margin: 0 0 var(--s-3);
	}
	.list,
	.shares {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.row-btn {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		width: 100%;
		background: none;
		text-align: left;
		min-height: 60px;
	}
	.main {
		flex: 1;
		display: grid;
	}
	.name {
		font-weight: 700;
	}
	.av {
		flex: none;
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		border-radius: 50%;
		font-weight: 700;
		color: #1a1210;
	}
	.owes {
		font-weight: 700;
	}
	.shares {
		padding: 0 0 var(--s-2) 52px;
		display: grid;
		gap: var(--s-2);
	}
	.shares li {
		display: flex;
		align-items: center;
		gap: var(--s-2);
	}
	.shares li.done {
		opacity: 0.6;
	}
	.txt {
		flex: 1;
		display: grid;
		text-align: left;
		background: none;
		padding: 0;
	}
	.small-btn {
		min-height: 40px;
		padding: 0 var(--s-3);
		font-size: var(--t-sm);
		white-space: nowrap;
	}
	.credit {
		display: flex;
		justify-content: space-between;
		align-items: center;
		text-align: left;
		min-height: 56px;
	}
	.credit span:first-child {
		display: grid;
	}
	.err {
		color: var(--out, #e66);
	}
</style>
