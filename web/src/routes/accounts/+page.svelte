<script lang="ts">
	import BankMark, { bankOf } from '#lib/BankMark.svelte';
	import NetworkMark from '#lib/NetworkMark.svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { today } from '#lib/dates.ts';
	import { ledger, run, type Account } from '#lib/ledger.svelte.ts';
	import { inr, plain } from '#lib/money.ts';
	import Sheet from '#lib/Sheet.svelte';
	import Fresh from '#lib/Fresh.svelte';
	import GapNote from '#lib/GapNote.svelte';

	const KINDS: [string, string][] = [
		['savings', 'Savings account'],
		['current', 'Current account'],
		['credit_card', 'Credit card'],
		['cash', 'Cash'],
		['wallet', 'Wallet (Paytm, Amazon Pay, …)'],
		['upi_lite', 'UPI Lite'],
		['loan', 'Loan (money I owe)'],
		['lent', 'Money I lent'],
		['fd', 'Fixed deposit'],
		['rd', 'Recurring deposit'],
		['ppf', 'PPF'],
		['epf', 'EPF'],
		['vpf', 'VPF'],
		['nps', 'NPS'],
		['mutual_fund', 'Mutual funds'],
		['broker', 'Stocks (demat)'],
		['bond', 'Bonds'],
		['gold', 'Gold'],
		['property', 'Property'],
		['vehicle', 'Vehicle'],
		['insurance', 'Insurance with cash value'],
		['other_asset', 'Other asset'],
		['other_liability', 'Other debt']
	];
	const LIABILITY = ['credit_card', 'loan', 'other_liability'];
	const kindLabel = (k: string) => KINDS.find((x) => x[0] === k)?.[1] ?? k;

	const live = $derived(ledger.accounts.filter((a) => !a.archived));
	const archived = $derived(ledger.accounts.filter((a) => a.archived));
	const have = $derived(live.filter((a) => a.class === 'asset').reduce((s, a) => s + a.balance_minor, 0));
	const owe = $derived(live.filter((a) => a.class === 'liability').reduce((s, a) => s + a.balance_minor, 0));

	// ---------------------------------------------------------------- form
	let editing = $state<Account | 'new' | null>(null);
	let kind = $state('savings');
	let name = $state('');
	let institution = $state('');
	let last4 = $state('');
	let network = $state('');
	let balance = $state('');
	let asOf = $state(today());
	let limit = $state('');
	let stmtDay = $state('');
	let dueDay = $state('');
	let error = $state('');
	let busy = $state(false);
	const liability = $derived(LIABILITY.includes(editing && editing !== 'new' ? editing.kind : kind));

	let recDay = $state(today());
	let recBal = $state('');
	async function reconcile(a: Account) {
		const minor = Math.round(Number(recBal.replace(/[,₹\s]/g, '')) * 100);
		if (!Number.isFinite(minor)) return;
		await run('account.reconcile', { account_id: a.id, up_to: recDay, balance_minor: minor }, `Checked and locked up to ${recDay}`);
		recBal = '';
	}
	async function unlock(a: Account) {
		await run('account.unlock', { account_id: a.id }, 'Unlocked');
	}

	function open(a: Account | 'new') {
		error = '';
		if (a === 'new') {
			kind = 'credit_card';
			name = institution = last4 = balance = limit = stmtDay = dueDay = '';
			asOf = today();
		} else {
			kind = a.kind;
			name = a.name;
			institution = a.institution ?? '';
			last4 = a.last4 ?? '';
			network = a.network ?? '';
			balance = plain(LIABILITY.includes(a.kind) ? -a.opening_minor : a.opening_minor);
			if (balance === '0.00') balance = '';
			asOf = a.opening_date;
			limit = a.card?.limit_minor != null ? plain(a.card.limit_minor) : '';
			stmtDay = a.card?.statement_day ? String(a.card.statement_day) : '';
			dueDay = a.card?.due_day ? String(a.card.due_day) : '';
		}
		editing = a;
	}

	function close() {
		editing = null;
		if (page.url.searchParams.get('new')) goto('/accounts', { replace: true });
	}

	async function save(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = '';
		const amount = balance.trim() ? (liability ? '-' : '') + balance.trim() : '0';
		const card =
			(editing === 'new' ? kind : (editing as Account).kind) === 'credit_card'
				? { limit, statement_day: stmtDay ? Number(stmtDay) : null, due_day: dueDay ? Number(dueDay) : null }
				: undefined;
		try {
			if (editing === 'new') {
				await run(
					'account.create',
					{ name, kind, institution, last4, opening: amount, opening_date: asOf, card },
					'Account added'
				);
			} else if (editing) {
				await run(
					'account.update',
					{ id: editing.id, if_updated_at: editing.updated_at, name, institution, last4, network, opening: amount, opening_date: asOf, card },
					'Account saved'
				);
			}
			close();
		} catch (err) {
			error = (err as Error).message;
		} finally {
			busy = false;
		}
	}

	async function archive(a: Account, on: boolean) {
		busy = true;
		try {
			await run('account.archive', { id: a.id, archived: on }, on ? 'Account archived' : 'Account restored');
			close();
		} catch (err) {
			error = (err as Error).message;
		} finally {
			busy = false;
		}
	}
</script>

<div class="spread">
	<h1>Accounts</h1>
</div>
<p class="muted">
	Every place that holds your money or a debt is an account: bank, card, cash, wallet, loan. Moving
	money between them is a transfer, never spending.
</p>

<div class="addrow"><button onclick={() => open('new')}>+ Add a credit card</button></div>

{#if live.length}
	<section class="card">
		<ul>
			{#each live as a (a.id)}
				<li>
					<button class="row-btn" onclick={() => open(a)}>
						<span class="main">
							<span class="name"><Fresh account={a.id} /><BankMark bank={bankOf(a.institution, a.name)} size={16} /> {a.name} <NetworkMark network={a.network} size={11} /></span>
							<span class="muted small">
								{kindLabel(a.kind)}{a.institution ? ` · ${a.institution}` : ''}{a.last4 ? ` ••${a.last4}` : ''}
							</span>
						</span>
						<span class="amount" class:in={a.class === 'asset' && a.balance_minor > 0}>{inr(a.balance_minor)}</span>
					</button>
					<GapNote account={a} />
					{#if a.lock}
						<p class="muted small lockline" class:warn={a.lock.now_minor !== a.lock.balance_minor}>
							🔒 Checked up to {a.lock.up_to}{a.lock.now_minor !== a.lock.balance_minor
								? ` · a new line changed it by ${inr(a.lock.now_minor - a.lock.balance_minor)}`
								: ''}
						</p>
					{/if}
				</li>
			{/each}
		</ul>
		<p class="muted small total">
			You have {inr(have)}{owe < 0 ? ` · you owe ${inr(-owe)}` : ''} · net {inr(have + owe)}
		</p>
	</section>
{:else}
	<section class="card empty">
		<p>No accounts yet. They appear after your first bank fetch. <a href="/banks">Add your bank</a></p>
	</section>
{/if}

{#if archived.length}
	<details class="card">
		<summary>Archived ({archived.length})</summary>
		<ul>
			{#each archived as a (a.id)}
				<li class="spread">
					<span>{a.name}</span>
					<button onclick={() => archive(a, false)} disabled={busy}>Restore</button>
				</li>
			{/each}
		</ul>
	</details>
{/if}

{#if editing}
	<Sheet title={editing === 'new' ? 'Add a credit card' : 'Edit account'} onclose={close}>
		<form class="stack" onsubmit={save}>
			{#if editing === 'new'}
				<p class="muted small">Bank accounts come from your bank. A credit card is added here, so you can track its bills.</p>
			{/if}
			<label>
				Name
				<input bind:value={name} maxlength="60" placeholder="SBI savings, HDFC card, Cash" required />
			</label>
			<div class="grid2">
				<label>Bank (optional)<input bind:value={institution} maxlength="60" /></label>
				<label>Last 4 digits (optional)<input bind:value={last4} inputmode="numeric" maxlength="4" pattern={'[0-9]{4}'} /></label>
			</div>
			{#if editing !== 'new'}
				<label
					>Card network (optional)
					<select bind:value={network}>
						<option value="">None</option>
						<option value="visa">VISA</option>
						<option value="rupay">RuPay</option>
						<option value="mastercard">Mastercard</option>
						<option value="amex">American Express</option>
						<option value="diners">Diners Club</option>
					</select>
				</label>
			{/if}
			<p class="muted small">The balance and payments come from your bank.</p>
			{#if error}<div class="error" role="alert">{error}</div>{/if}
			<div class="row">
				<button class="primary" type="submit" disabled={busy || !name.trim()}>{busy ? 'Saving…' : 'Save'}</button>
				{#if editing !== 'new'}
					<button type="button" class="danger" disabled={busy} onclick={() => archive(editing as Account, true)}>Archive</button>
				{/if}
			</div>
		</form>
			{#if editing && editing !== 'new'}
			{@const a = editing}
			<section class="stack rec">
				<h3>Check against the bank</h3>
				{#if a.lock}
					<p class="muted small">Locked up to {a.lock.up_to} at {inr(a.lock.balance_minor)}. Payments on or before that day cannot change.</p>
					<button onclick={() => unlock(a)}>Unlock</button>
				{:else}
					<p class="muted small">Enter the balance the bank shows at the end of a day. If Pennywise agrees, payments up to that day are locked.</p>
				{/if}
				<div class="two">
					<label>Day<input type="date" bind:value={recDay} max={today()} /></label>
					<label>Bank balance ₹<input inputmode="decimal" bind:value={recBal} placeholder="12,345.67" /></label>
				</div>
				<button class="primary" disabled={!recBal.trim()} onclick={() => reconcile(a)}>Check and lock</button>
			</section>
		{/if}
	</Sheet>
{/if}

<style>
	.addrow {
		display: flex;
		justify-content: flex-end;
		margin-bottom: var(--s-2);
	}
	.lockline {
		margin: 2px 0 0;
		padding-left: var(--s-4);
	}
	.lockline.warn {
		color: var(--warn, var(--accent-ink));
	}
	.rec {
		margin-top: var(--s-5);
		padding-top: var(--s-4);
		border-top: 1px solid var(--line, var(--surface));
	}
	.rec h3 {
		margin: 0;
	}
	.two {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--s-2);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li + li {
		border-top: 1px solid var(--line);
	}
	li.spread {
		padding: var(--s-2) 0;
	}
	.row-btn {
		display: flex;
		width: 100%;
		align-items: center;
		justify-content: space-between;
		gap: var(--s-3);
		background: none;
		border: 0;
		text-align: left;
		font-weight: 400;
		padding: var(--s-3) var(--s-1);
		min-height: 56px;
	}
	.name {
		display: inline-flex;
		align-items: center;
		gap: var(--s-2);
	}
	.main {
		display: grid;
	}
	.small {
		font-size: var(--t-sm);
	}
	.total {
		margin: var(--s-3) 0 0;
	}
	summary {
		cursor: pointer;
		color: var(--muted);
	}
</style>
