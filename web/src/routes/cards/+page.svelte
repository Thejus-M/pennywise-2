<!-- Card bills: each credit card's bill (entered from the statement), the
     payments to it found in the bank lines, and its state. -->
<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import { dayLabel, today } from '#lib/dates.ts';
	import { buzz } from '#lib/haptics.ts';
	import { ledger, run } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { app } from '#lib/session.svelte.ts';
	import Sheet from '#lib/Sheet.svelte';

	type Payment = { txn_id: string; booked_on: string; amount_minor: number };
	type Statement = {
		id: string;
		closes_on: string;
		due_on: string;
		amount_minor: number;
		min_due_minor: number | null;
		paid_marked: boolean;
		paid_minor: number;
		left_minor: number;
		state: 'paid' | 'part_paid' | 'not_paid' | 'overdue' | 'in_credit';
		days_left: number;
		payments: Payment[];
	};
	type Card = {
		account_id: string;
		name: string;
		last4: string | null;
		limit_minor: number | null;
		statement_day: number | null;
		due_day: number | null;
		next_closes_on: string | null;
		next_due_on: string | null;
		statements: Statement[];
	};

	const PILL: Record<Statement['state'], string> = {
		paid: 'Bill paid',
		part_paid: 'Part paid',
		not_paid: 'Not paid',
		overdue: 'Overdue',
		in_credit: 'In credit'
	};

	let cards = $state<Card[] | null>(null);
	let error = $state('');
	async function load() {
		try {
			cards = (await api<{ cards: Card[] }>(`/views/cards?today=${today()}`)).cards;
		} catch (e) {
			error = message(e);
		}
	}
	$effect(() => {
		void ledger.seq;
		if (!app.locked) load();
	});

	const toPay = $derived(
		(cards ?? []).reduce((a, c) => {
			const s = c.statements[0];
			return a + (s && s.state !== 'paid' && s.state !== 'in_credit' ? s.left_minor : 0);
		}, 0)
	);

	function dueText(s: Statement): string {
		if (s.state === 'paid') return s.paid_marked ? 'Marked as paid' : `Paid ${inr(s.paid_minor)}`;
		if (s.state === 'in_credit') return 'Nothing to pay';
		const d = s.days_left;
		const when = d > 0 ? `${d} day${d === 1 ? '' : 's'} left` : d === 0 ? 'due today' : `${-d} day${d === -1 ? '' : 's'} late`;
		return `${inr(s.left_minor)} to pay by ${dayLabel(s.due_on)} · ${when}`;
	}

	// Enter / edit a bill.
	type Form = { account_id: string; name: string; closes_on: string; due_on: string; amount: string; min: string };
	let form = $state<Form | null>(null);
	let busy = $state(false);
	let formError = $state('');
	function enter(c: Card, s?: Statement) {
		buzz('tap');
		formError = '';
		form = {
			account_id: c.account_id,
			name: c.name,
			closes_on: s?.closes_on ?? c.next_closes_on ?? today(),
			due_on: s?.due_on ?? c.next_due_on ?? today(),
			amount: s ? String(s.amount_minor / 100) : '',
			min: s?.min_due_minor != null ? String(s.min_due_minor / 100) : ''
		};
	}
	const minor = (t: string) => Math.round(Number(t.replace(/[,₹\s]/g, '')) * 100);
	async function save() {
		if (!form) return;
		const amount = minor(form.amount);
		if (!form.amount.trim() || !Number.isFinite(amount)) {
			formError = 'Enter the bill amount from the statement.';
			return;
		}
		busy = true;
		try {
			await run(
				'card.statement_set',
				{
					account_id: form.account_id,
					closes_on: form.closes_on,
					due_on: form.due_on,
					amount_minor: amount,
					min_due_minor: form.min.trim() ? minor(form.min) : null
				},
				'Bill saved'
			);
			buzz('select');
			form = null;
		} catch (e) {
			buzz('warn');
			formError = message(e);
		} finally {
			busy = false;
		}
	}
	async function markPaid(s: Statement) {
		await run('card.mark_paid', { id: s.id, paid: !s.paid_marked }, s.paid_marked ? 'Not marked as paid' : 'Marked as paid');
	}
	async function removeBill(s: Statement) {
		await run('card.statement_remove', { id: s.id }, 'Bill removed');
	}
</script>

<svelte:head><title>Card bills · Pennywise</title></svelte:head>

<h1>Card bills</h1>
{#if error}<p class="err">{error}</p>{/if}

{#if cards === null}
	<p class="muted">Loading…</p>
{:else if !cards.length}
	<section class="card empty">
		<p>No credit cards yet. Add one in <a href="/accounts">Accounts</a> (type: Credit card), with its bill day and due day.</p>
	</section>
{:else}
	<p class="lead">
		{#if toPay > 0}To pay: <strong class="num">{inr(toPay)}</strong>{:else}No card bill to pay.{/if}
	</p>
	{#each cards as c (c.account_id)}
		{@const s = c.statements[0]}
		<section class="card bill">
			<div class="head">
				<span class="nm">{c.name}{c.last4 ? ` ••${c.last4}` : ''}</span>
				{#if s}<span class="pill {s.state}">{PILL[s.state]}</span>{/if}
			</div>
			{#if s}
				<div class="amt num" class:paid={s.state === 'paid' || s.state === 'in_credit'}>{inr(Math.abs(s.amount_minor))}</div>
				<p class="small due {s.state}">{dueText(s)}</p>
				<p class="muted small">
					Bill of {dayLabel(s.closes_on)}{s.min_due_minor ? ` · minimum ${inr(s.min_due_minor)}` : ''}{s.paid_minor > 0 && s.state !== 'paid' ? ` · paid ${inr(s.paid_minor)} so far` : ''}
				</p>
				{#if s.payments.length}
					<ul class="pays">
						{#each s.payments as p (p.txn_id)}
							<li><button class="pay" onclick={() => (ledger.openTxn = p.txn_id)}><span>Paid {dayLabel(p.booked_on)}</span><span class="num">{inr(p.amount_minor)}</span></button></li>
						{/each}
					</ul>
				{/if}
				<div class="row">
					{#if c.next_closes_on && c.next_closes_on > s.closes_on}
						<button class="primary" onclick={() => enter(c)}>Enter the new bill</button>
					{/if}
					<button onclick={() => markPaid(s)}>{s.paid_marked ? 'Not paid' : 'Mark paid'}</button>
					<button class="link" onclick={() => enter(c, s)}>Edit</button>
				</div>
				{#if c.statements.length > 1}
					<details>
						<summary class="muted small">Earlier bills</summary>
						<ul class="old">
							{#each c.statements.slice(1) as o (o.id)}
								<li>
									<span>{dayLabel(o.closes_on)}</span>
									<span class="num">{inr(Math.abs(o.amount_minor))}</span>
									<span class="pill {o.state}">{PILL[o.state]}</span>
									<button class="link" onclick={() => removeBill(o)} aria-label="Remove the bill of {o.closes_on}">×</button>
								</li>
							{/each}
						</ul>
					</details>
				{/if}
			{:else}
				<p class="muted">No bill yet. Enter the amount from your card statement; Pennywise finds the payments in your bank lines.</p>
				<button class="primary" onclick={() => enter(c)}>Enter the bill</button>
			{/if}
		</section>
	{/each}
	<p class="muted small">Payments count when they reach the card, or when a bank line is a card bill payment (with the card's last 4 digits when you have more than one card).</p>
{/if}

{#if form}
	{@const f = form}
	<Sheet title="Bill · {f.name}" onclose={() => (form = null)}>
		<form class="stack" onsubmit={(e) => (e.preventDefault(), save())}>
			<label>Bill amount ₹<input inputmode="decimal" bind:value={f.amount} placeholder="12,450.00" /></label>
			<label>Minimum due ₹ (optional)<input inputmode="decimal" bind:value={f.min} /></label>
			<div class="two">
				<label>Bill day<input type="date" bind:value={f.closes_on} /></label>
				<label>Due day<input type="date" bind:value={f.due_on} /></label>
			</div>
			<p class="muted small">A negative amount means the card holds your money (in credit).</p>
			{#if formError}<p class="err">{formError}</p>{/if}
			<button class="primary" type="submit" disabled={busy}>Save the bill</button>
		</form>
	</Sheet>
{/if}

<style>
	.lead {
		font-size: var(--t-lg);
		margin: 0 0 var(--s-3);
	}
	.bill {
		display: grid;
		gap: var(--s-1);
		margin-bottom: var(--s-3);
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: var(--s-2);
	}
	.nm {
		font-weight: 700;
	}
	.amt {
		font-size: var(--t-xl, 2rem);
		font-weight: 800;
		color: var(--out);
	}
	.amt.paid {
		color: var(--in);
	}
	.pill {
		padding: 2px 10px;
		border-radius: 999px;
		font-size: var(--t-sm);
		font-weight: 700;
		white-space: nowrap;
		--c: var(--muted);
		color: var(--c);
		background: color-mix(in srgb, var(--c) 16%, transparent);
	}
	.pill.paid,
	.pill.in_credit {
		--c: var(--in);
	}
	.pill.overdue,
	.pill.not_paid {
		--c: var(--out);
	}
	.pill.part_paid {
		--c: var(--accent-ink);
	}
	.due {
		margin: 0;
		font-weight: 600;
	}
	.due.overdue {
		color: var(--out);
	}
	.due.paid {
		color: var(--in);
	}
	p {
		margin: 0;
	}
	.pays,
	.old {
		list-style: none;
		margin: var(--s-2) 0 0;
		padding: 0;
	}
	.pay {
		display: flex;
		justify-content: space-between;
		width: 100%;
		background: none;
		min-height: 40px;
		padding: 0;
	}
	.old li {
		display: grid;
		grid-template-columns: 1fr auto auto auto;
		gap: var(--s-2);
		align-items: center;
		min-height: 40px;
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		gap: var(--s-2);
		margin-top: var(--s-3);
	}
	.link {
		background: none;
		color: var(--accent-ink);
	}
	.two {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--s-2);
	}
	.err {
		color: var(--out);
	}
</style>
