<!-- Step 18: the money plan. Every number comes from /views/plan, which reads
     the same derive tables as Home, so the two always agree. -->
<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import { today } from '#lib/dates.ts';
	import { ledger, run } from '#lib/ledger.svelte.ts';
	import Sheet from '#lib/Sheet.svelte';
	import { buzz } from '#lib/haptics.ts';
	import { ICON_SET } from '#lib/iconSet.ts';
	import { Target } from '@lucide/svelte';
	import { inr } from '#lib/money.ts';
	import { app } from '#lib/session.svelte.ts';

	type Plan = {
		month: string;
		days_left: number;
		income_minor: number;
		income_is_usual: boolean;
		spent_minor: number;
		bills_due_minor: number;
		safe_minor: number;
		safe_per_day_minor: number;
		usual_expense_minor: number;
		forecast_minor: number;
		savings: { month: string; income_minor: number; expense_minor: number; saved_minor: number; rate_pct: number | null }[];
		liquid_minor: number;
		usual_essential_minor: number;
		emergency_months_x10: number | null;
		leaks: { payee_id: string | null; name: string; n: number; average_minor: number; monthly_minor: number; yearly_minor: number }[];
		fy: { fy: number; income_minor: number; expense_minor: number; saved_minor: number }[];
		goals: Goal[];
	};
	type Goal = {
		id: string;
		name: string;
		icon: string | null;
		target_minor: number;
		by_on: string | null;
		account_id: string | null;
		account_name: string | null;
		saved_minor: number;
		pct: number;
		months_left: number | null;
		monthly_minor: number | null;
	};
	type GoalForm = { id: string | null; name: string; target: string; by_on: string; account_id: string; saved: string; icon: string | null };
	let form = $state<GoalForm | null>(null);
	let formError = $state('');
	let busy = $state(false);
	const rupees = (s: string) => Math.round(Number(s.replace(/[,₹\s]/g, '')) * 100);
	function addGoal() {
		buzz('tap');
		formError = '';
		form = { id: null, name: '', target: '', by_on: '', account_id: '', saved: '', icon: 'target' };
	}
	function editGoal(g: Goal) {
		buzz('tap');
		formError = '';
		form = { id: g.id, name: g.name, target: String(g.target_minor / 100), by_on: g.by_on ?? '', account_id: g.account_id ?? '', saved: g.account_id ? '' : String(g.saved_minor / 100), icon: g.icon };
	}
	async function saveGoal() {
		if (!form) return;
		const target = rupees(form.target);
		if (!form.name.trim() || !(target > 0)) {
			formError = 'Give it a name and an amount.';
			return;
		}
		const args = {
			name: form.name,
			target_minor: target,
			by_on: form.by_on || null,
			account_id: form.account_id || null,
			saved_minor: form.account_id ? 0 : rupees(form.saved || '0') || 0,
			icon: form.icon
		};
		busy = true;
		try {
			if (form.id) await run('goal.update', { id: form.id, ...args }, 'Goal saved');
			else await run('goal.add', args, `${form.name} added`);
			buzz('success');
			form = null;
		} catch (e) {
			buzz('warn');
			formError = message(e);
		} finally {
			busy = false;
		}
	}
	async function removeGoal(id: string) {
		await run('goal.remove', { id }, 'Goal removed');
		form = null;
	}
	const banks = $derived(ledger.accounts.filter((a) => !a.archived && a.class === 'asset'));
	let plan = $state<Plan | null>(null);
	let error = $state('');

	async function load() {
		try {
			plan = (await api<{ plan: Plan }>(`/views/plan?today=${today()}`)).plan;
		} catch (e) {
			error = message(e);
		}
	}
	$effect(() => {
		void ledger.seq;
		if (!app.locked) load();
	});

	const monthName = (m: string) => new Date(m + '-01T00:00:00').toLocaleString('en-IN', { month: 'short' });
	const fyName = (y: number) => `FY ${y}–${String((y + 1) % 100).padStart(2, '0')}`;
	const months = $derived(plan ? (plan.emergency_months_x10 ?? 0) / 10 : 0);
	const over = $derived(plan ? plan.forecast_minor - plan.usual_expense_minor : 0);
	const leakLink = (l: Plan["leaks"][number]) => `/txns?q=${encodeURIComponent(l.name)}`;
</script>

<svelte:head><title>Plan · Pennywise</title></svelte:head>

<h1>Plan</h1>
{#if error}<p class="error" role="alert">{error}</p>{/if}

{#if plan}
	{@const p = plan}
	<section class="hero">
		<p class="label">Safe to spend this month</p>
		<p class="big num">{inr(p.safe_minor, { short: true })}</p>
		<p class="muted">About <b class="num">{inr(p.safe_per_day_minor, { short: true })}</b> a day for the {p.days_left} days left.</p>
		<dl class="sum">
			<div><dt>Came in{p.income_is_usual ? ' (your usual, nothing yet)' : ''}</dt><dd class="num in">{inr(p.income_minor)}</dd></div>
			<div><dt>Spent so far</dt><dd class="num">−{inr(p.spent_minor)}</dd></div>
			<div><dt>Recurring payments still due</dt><dd class="num">−{inr(p.bills_due_minor)}</dd></div>
			<div class="total"><dt>Safe to spend</dt><dd class="num">{inr(p.safe_minor)}</dd></div>
		</dl>
	</section>

	<section>
		<h2>Month end</h2>
		<p>
			At your usual pace you will spend about <b class="num">{inr(p.forecast_minor, { short: true })}</b> this month.
			{#if p.usual_expense_minor > 0}
				{#if over > 0}That is <b class="num warn">{inr(over, { short: true })} more</b> than a usual month.
				{:else}That is <b class="num in">{inr(-over, { short: true })} less</b> than a usual month.{/if}
			{/if}
		</p>
	</section>

	{#if p.savings.length}
		<section>
			<h2>How much you kept</h2>
			<ul class="bars">
				{#each p.savings as s (s.month)}
					<li>
						<span class="m">{monthName(s.month)}</span>
						<span class="track"><span class="fill" class:neg={(s.rate_pct ?? 0) < 0} style="width: {Math.min(100, Math.abs(s.rate_pct ?? 0))}%"></span></span>
						<span class="v num">{s.rate_pct === null ? '—' : `${s.rate_pct}%`}</span>
					</li>
				{/each}
			</ul>
			<p class="muted small">Money in minus spending, as a share of money in. Moves between your own accounts do not count.</p>
		</section>
	{/if}

	<section>
		<h2>Emergency fund</h2>
		{#if p.emergency_months_x10 === null}
			<p class="muted">After a month of spending, this shows how long your cash would last.</p>
		{:else}
			<p>Your bank and cash balance (<b class="num">{inr(p.liquid_minor, { short: true })}</b>) covers <b class="num">{months.toFixed(1)} months</b> of essential spending.</p>
			<div class="meter" role="meter" aria-valuemin="0" aria-valuemax="6" aria-valuenow={months} aria-label="Months covered, aim for 6">
				<span style="width: {Math.min(100, (months / 6) * 100)}%"></span>
			</div>
			<p class="muted small">{months >= 6 ? 'You have the usual 6 months put by.' : `Aim for 6 months: about ${inr(p.usual_essential_minor * 6 - p.liquid_minor, { short: true })} more.`}</p>
		{/if}
	</section>

	<section>
		<div class="sechead"><h2>Goals</h2><button class="link" onclick={addGoal}>+ Add a goal</button></div>
		{#if p.goals.length}
			<ul class="goals">
				{#each p.goals as g (g.id)}
					{@const I = (g.icon && ICON_SET[g.icon]) || Target}
					<li>
						<button class="goal" onclick={() => editGoal(g)}>
							<span class="gi"><I size={22} strokeWidth={1.8} /></span>
							<span class="gb">
								<span class="gt"><b>{g.name}</b><span class="num">{g.pct}%</span></span>
								<span class="track"><span class="fill" style="width: {g.pct}%"></span></span>
								<small class="muted num">
									{inr(g.saved_minor, { short: true })} of {inr(g.target_minor, { short: true })}{g.account_name ? ` · in ${g.account_name}` : ''}
									{#if g.monthly_minor !== null && g.pct < 100} · put by {inr(g.monthly_minor, { short: true })} a month{/if}
								</small>
							</span>
						</button>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="muted">Saving for something? Add a goal and see how much to put by each month.</p>
		{/if}
	</section>

	<section>
		<h2>Small leaks</h2>
		{#if p.leaks.length}
			<ul class="rows">
				{#each p.leaks as l (l.name)}
					<li>
						<a href={leakLink(l)}>
							<span class="n">{l.name}<small class="muted">{l.n} times in 90 days · about {inr(l.average_minor, { short: true })} each</small></span>
							<span class="num r">{inr(l.monthly_minor, { short: true })}/month<small class="muted">{inr(l.yearly_minor, { short: true })} a year</small></span>
						</a>
					</li>
				{/each}
			</ul>
		{:else}
			<p class="muted">No small, frequent payments add up yet.</p>
		{/if}
	</section>

	{#if p.fy.length}
		<section>
			<h2>Financial year</h2>
			<ul class="rows">
				{#each p.fy as f (f.fy)}
					<li class="fy">
						<span class="n">{fyName(f.fy)}</span>
						<span class="num">In {inr(f.income_minor, { short: true })} · Spent {inr(f.expense_minor, { short: true })} · Kept <b class={f.saved_minor < 0 ? 'warn' : 'in'}>{inr(f.saved_minor, { short: true })}</b></span>
					</li>
				{/each}
			</ul>
		</section>
	{/if}
{:else if !error}
	<p class="muted">Working it out…</p>
{/if}

{#if form}
	{@const f = form}
	<Sheet title={f.id ? 'Edit goal' : 'New goal'} onclose={() => (form = null)}>
		<form class="stack" onsubmit={(e) => (e.preventDefault(), saveGoal())}>
			<label>Name<input bind:value={f.name} maxlength="80" placeholder="Goa trip" /></label>
			<label>How much<input bind:value={f.target} inputmode="decimal" placeholder="30,000" /></label>
			<label>By when (optional)<input type="date" bind:value={f.by_on} /></label>
			<label
				>Kept in
				<select bind:value={f.account_id}>
					<option value="">Not in one account: I say how much</option>
					{#each banks as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
				</select>
			</label>
			{#if !f.account_id}<label>Put by so far<input bind:value={f.saved} inputmode="decimal" placeholder="0" /></label>{/if}
			{#if formError}<p class="error" role="alert">{formError}</p>{/if}
			<button class="primary" type="submit" disabled={busy}>{f.id ? 'Save' : 'Add goal'}</button>
			{#if f.id}<button type="button" class="link danger" onclick={() => removeGoal(f.id!)}>Remove this goal</button>{/if}
		</form>
	</Sheet>
{/if}

<style>
	.sechead {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
	}
	.link {
		background: none;
		padding: 0;
		min-height: 44px;
		color: var(--accent-ink);
	}
	.danger {
		color: var(--out);
	}
	.goals {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.goal {
		display: flex;
		gap: var(--s-3);
		width: 100%;
		background: none;
		padding: var(--s-2) 0;
		text-align: left;
		color: var(--fg);
		align-items: center;
	}
	.gi {
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border-radius: 50%;
		background: var(--surface);
		color: var(--accent-ink);
		flex: none;
	}
	.gb {
		flex: 1;
		display: flex;
		flex-direction: column;
		gap: 4px;
		min-width: 0;
	}
	.gt {
		display: flex;
		justify-content: space-between;
	}
	section {
		margin-top: var(--s-6);
	}
	h2 {
		font-size: var(--t-md);
		color: var(--muted);
		margin: 0 0 var(--s-2);
	}
	.hero {
		margin-top: var(--s-3);
		background: var(--surface);
		border-radius: 20px;
		padding: var(--s-4);
	}
	.label {
		margin: 0;
		color: var(--muted);
	}
	.big {
		margin: 0;
		font-size: clamp(2.4rem, 11vw, 3.4rem);
		font-weight: 800;
		color: var(--accent-ink);
	}
	.sum {
		margin: var(--s-3) 0 0;
	}
	.sum div {
		display: flex;
		justify-content: space-between;
		gap: var(--s-2);
		padding: 6px 0;
		border-top: 1px solid var(--line);
	}
	.sum dt {
		color: var(--muted);
	}
	.sum dd {
		margin: 0;
	}
	.sum .total dt,
	.sum .total dd {
		color: var(--fg);
		font-weight: 700;
	}
	.in {
		color: var(--in);
	}
	.warn {
		color: var(--out);
	}
	.bars {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.bars li {
		display: grid;
		grid-template-columns: 3em 1fr 3.5em;
		align-items: center;
		gap: var(--s-2);
		min-height: 32px;
	}
	.track {
		height: 10px;
		border-radius: 5px;
		background: var(--surface);
		overflow: hidden;
	}
	.fill {
		display: block;
		height: 100%;
		border-radius: 0 4px 4px 0;
		background: var(--accent);
	}
	.fill.neg {
		background: var(--out);
	}
	.v {
		text-align: right;
	}
	.meter {
		height: 12px;
		border-radius: 6px;
		background: var(--surface);
		overflow: hidden;
		margin: var(--s-2) 0;
	}
	.meter span {
		display: block;
		height: 100%;
		background: var(--in);
		border-radius: 0 4px 4px 0;
	}
	.rows {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.rows li {
		border-bottom: 1px solid var(--line);
	}
	.rows a,
	.rows .fy {
		display: flex;
		justify-content: space-between;
		gap: var(--s-3);
		padding: var(--s-2) 0;
		min-height: 52px;
		align-items: center;
		color: var(--fg);
		text-decoration: none;
	}
	.rows .fy {
		flex-wrap: wrap;
	}
	.n,
	.r {
		display: flex;
		flex-direction: column;
	}
	.r {
		text-align: right;
	}
	small {
		font-size: var(--t-sm);
	}
</style>
