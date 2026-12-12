<!-- Bank lines the import could not place (build step 4). Each could be one of
     a few payments already saved, or a new one; the user decides, with undo. -->
<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import { dayLabel } from '#lib/dates.ts';
	import { buzz } from '#lib/haptics.ts';
	import { accountName, categoryLabel, ledger, run } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { app } from '#lib/session.svelte.ts';

	type Candidate = { id: string; booked_on: string; amount_minor: number; text: string; category_id: string | null };
	type Held = {
		observation_id: string;
		account_id: string;
		posted_on: string;
		amount_minor: number;
		text: string;
		balance_minor: number | null;
		candidates: Candidate[];
	};

	let held = $state<Held[]>([]);
	let loaded = $state(false);
	let error = $state('');
	let busy = $state('');

	async function load() {
		try {
			held = (await api<{ held: Held[] }>('/views/held')).held;
			error = '';
		} catch (e) {
			error = message(e);
		}
		loaded = true;
	}

	$effect(() => {
		void ledger.seq;
		if (!app.locked) load();
	});

	async function pick(h: Held, txnId: string | null) {
		busy = h.observation_id;
		try {
			if (txnId) await run('import.resolve', { observation_id: h.observation_id, txn_id: txnId }, 'Linked to that payment');
			else await run('import.resolve_new', { observation_id: h.observation_id }, 'Saved as a new payment');
			buzz('select');
			await load();
		} catch (e) {
			buzz('warn');
			error = message(e);
		}
		busy = '';
	}
</script>

<a class="back" href="/banks"
	><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 6l-6 6 6 6" /></svg>Banks</a
>
<h1>Needs a look</h1>
<p class="muted lead">
	Your bank showed these lines, but each one could be more than one payment you already have. Say which it is,
	so nothing is counted twice or missed.
</p>

{#if error}<div class="error" role="alert">{error}</div>{/if}

{#if loaded && !held.length}
	<div class="empty">
		<p class="empty-title">Nothing waiting</p>
		<p class="muted">Every bank line has its place.</p>
	</div>
{/if}

{#each held as h (h.observation_id)}
	<section class="line">
		<div class="bank">
			<span class="muted small">{dayLabel(h.posted_on)} · {accountName(h.account_id)}</span>
			<div class="spread">
				<strong class="text">{h.text}</strong>
				<span class="amount num" class:in={h.amount_minor > 0} class:out={h.amount_minor < 0}
					>{inr(h.amount_minor, { sign: true })}</span
				>
			</div>
		</div>
		<p class="ask">It is the same as:</p>
		<ul>
			{#each h.candidates as c (c.id)}
				<li>
					<button class="row-btn" disabled={!!busy} onclick={() => pick(h, c.id)}>
						<span class="main">
							<span class="ctext">{c.text}</span>
							<span class="muted small">{dayLabel(c.booked_on)}{c.category_id ? ` · ${categoryLabel(c.category_id)}` : ''}</span>
						</span>
						<span class="amount num">{inr(c.amount_minor, { sign: true })}</span>
					</button>
				</li>
			{/each}
		</ul>
		<button class="new" disabled={!!busy} onclick={() => pick(h, null)}>
			{busy === h.observation_id ? 'Saving…' : 'None of these: a new payment'}
		</button>
	</section>
{/each}

<style>
	.back {
		display: inline-flex;
		align-items: center;
		gap: 2px;
		min-height: 44px;
		margin-left: -8px;
		color: var(--muted);
		text-decoration: none;
		font-weight: 600;
	}
	.back svg {
		width: 20px;
		height: 20px;
	}
	.lead {
		max-width: 60ch;
	}
	.line {
		padding: var(--s-4) 0;
		border-bottom: 1px solid var(--line);
	}
	.bank {
		display: grid;
		gap: 2px;
		padding: var(--s-3);
		border-radius: var(--radius);
		background: var(--surface);
	}
	.text {
		font-size: var(--t-row);
		overflow-wrap: anywhere;
	}
	.ask {
		margin: var(--s-3) 0 var(--s-1);
		font-size: var(--t-sm);
		font-weight: 650;
		color: var(--muted);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li + li {
		border-top: 1px solid var(--line);
	}
	.row-btn {
		display: flex;
		width: 100%;
		align-items: center;
		gap: var(--s-3);
		text-align: left;
		background: none;
		padding: var(--s-2) 0;
		min-height: 56px;
		font-weight: 400;
	}
	.main {
		flex: 1;
		min-width: 0;
		display: grid;
	}
	.ctext {
		font-weight: 650;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.new {
		width: 100%;
		margin-top: var(--s-2);
	}
</style>
