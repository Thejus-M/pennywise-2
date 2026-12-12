<!-- Envelopes (the widget's money plan): every rupee of a month gets a job.
     Spending in an envelope's categories comes out of it. -->
<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import { app } from '#lib/session.svelte.ts';
	import { buzz } from '#lib/haptics.ts';
	import { categoryLabel, ledger, run } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import Sheet from '#lib/Sheet.svelte';

	type Env = { id: string; name: string; group: string; category_ids: string[]; assigned_minor: number; spent_minor: number; left_minor: number };
	type Plan = { month: string; envelopes: Env[]; income_minor: number; assigned_minor: number; to_assign_minor: number; outside_minor: number };
	const GROUPS = [
		['fixed', 'Fixed'],
		['living', 'Living'],
		['lifestyle', 'Lifestyle'],
		['goals', 'Goals']
	] as const;

	const now = new Date();
	let month = $state(`${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, '0')}`);
	let plan = $state<Plan | null>(null);
	let error = $state('');
	let edit = $state<{ id?: string; name: string; group: string; cats: string[] } | null>(null);
	let amountFor = $state<{ e: Env; v: string } | null>(null);

	async function load() {
		try {
			plan = await api<Plan>(`/views/envelopes?month=${month}`);
		} catch (e) {
			error = message(e);
		}
	}
	$effect(() => {
		void ledger.seq;
		void month;
		if (!app.locked) load();
	});

	function shift(n: number) {
		buzz('tap');
		const [y, m] = month.split('-').map(Number);
		const d = new Date(y, m - 1 + n, 1);
		month = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`;
	}
	const monthName = $derived(new Date(`${month}-01T00:00:00`).toLocaleDateString('en-IN', { month: 'long', year: 'numeric' }));
	const spendCats = $derived(ledger.categories.filter((c) => c.flow === 'expense' && !c.parent_id && !c.archived));

	async function seed() {
		await run('envelope.seed', {}, 'Envelopes made');
	}
	async function saveAmount() {
		if (!amountFor) return;
		const v = Math.max(0, Math.round(Number(amountFor.v.replace(/[,₹\s]/g, '')) * 100) || 0);
		await run('envelope.assign', { month, amounts: { [amountFor.e.id]: v } }, 'Amount saved');
		amountFor = null;
	}
	/** Give each envelope what it had last month. */
	async function copyLast() {
		const [y, m] = month.split('-').map(Number);
		const d = new Date(y, m - 2, 1);
		const prev = `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}`;
		try {
			const p = await api<Plan>(`/views/envelopes?month=${prev}`);
			const amounts = Object.fromEntries(p.envelopes.filter((e) => e.assigned_minor > 0).map((e) => [e.id, e.assigned_minor]));
			if (!Object.keys(amounts).length) return void (error = 'Last month has no amounts.');
			await run('envelope.assign', { month, amounts }, 'Copied from last month');
		} catch (e) {
			error = message(e);
		}
	}
	async function saveEnv() {
		if (!edit) return;
		await run('envelope.set', { id: edit.id, name: edit.name, group: edit.group, category_ids: edit.cats }, 'Envelope saved');
		edit = null;
	}
	async function removeEnv() {
		if (!edit?.id) return;
		await run('envelope.remove', { id: edit.id }, 'Envelope removed');
		edit = null;
	}
	function cats(e: Env) {
		return e.category_ids.map((c) => categoryLabel(c)).filter(Boolean).join(', ');
	}
</script>

<svelte:head><title>Envelopes · Pennywise</title></svelte:head>

<h1>Envelopes</h1>
<div class="month">
	<button class="small-btn" aria-label="Month before" onclick={() => shift(-1)}>‹</button>
	<strong>{monthName}</strong>
	<button class="small-btn" aria-label="Month after" onclick={() => shift(1)}>›</button>
</div>
{#if error}<p class="err">{error}</p>{/if}

{#if plan === null}
	<p class="muted">Loading…</p>
{:else if !plan.envelopes.length}
	<section class="card empty">
		<p>Give every rupee a job. Start with the usual envelopes (rent, groceries, food out, goals…) and change them after.</p>
		<button class="primary" onclick={seed}>Make the usual envelopes</button>
	</section>
{:else}
	<section class="card sum">
		<div><span class="muted small">Came in</span><span class="num">{inr(plan.income_minor)}</span></div>
		<div><span class="muted small">Given to envelopes</span><span class="num">{inr(plan.assigned_minor)}</span></div>
		<div>
			<span class="muted small">{plan.to_assign_minor >= 0 ? 'Still to give' : 'Given more than came in'}</span>
			<span class="num" class:bad={plan.to_assign_minor < 0}>{inr(Math.abs(plan.to_assign_minor))}</span>
		</div>
		{#if plan.outside_minor}<p class="muted small">{inr(plan.outside_minor)} spent in categories no envelope holds.</p>{/if}
		<button class="link small" onclick={copyLast}>Same amounts as last month</button>
	</section>
	{#each GROUPS as [g, label] (g)}
		{@const list = plan.envelopes.filter((e) => e.group === g)}
		{#if list.length}
			<h2>{label}</h2>
			<section class="card">
				<ul class="list">
					{#each list as e (e.id)}
						{@const pct = e.assigned_minor ? Math.min(100, Math.round((e.spent_minor / e.assigned_minor) * 100)) : e.spent_minor ? 100 : 0}
						<li class="env">
							<button class="top" onclick={() => (buzz('tap'), (edit = { id: e.id, name: e.name, group: e.group, cats: [...e.category_ids] }))}>
								<span class="name">{e.name}</span>
								<span class="muted small cats">{cats(e) || 'Money set aside'}</span>
							</button>
							<button class="amt" onclick={() => (buzz('tap'), (amountFor = { e, v: e.assigned_minor ? String(e.assigned_minor / 100) : '' }))}>
								<span class="num" class:bad={e.left_minor < 0}>{inr(e.left_minor)}</span>
								<span class="muted small">left of {inr(e.assigned_minor)}</span>
							</button>
							<div class="bar"><i style:width="{pct}%" class:over={e.left_minor < 0}></i></div>
						</li>
					{/each}
				</ul>
			</section>
		{/if}
	{/each}
	<button class="link" onclick={() => (edit = { name: '', group: 'living', cats: [] })}>+ New envelope</button>
{/if}

{#if amountFor}
	<Sheet title="{amountFor.e.name} · {monthName}" onclose={() => (amountFor = null)}>
		<form class="f" onsubmit={(e) => (e.preventDefault(), saveAmount())}>
			<label>Amount for this month<input inputmode="decimal" bind:value={amountFor.v} placeholder="0" /></label>
			<p class="muted small">Spent so far: {inr(amountFor.e.spent_minor)}</p>
			<button class="primary" type="submit">Save</button>
		</form>
	</Sheet>
{/if}

{#if edit}
	<Sheet title={edit.id ? 'Edit envelope' : 'New envelope'} onclose={() => (edit = null)}>
		<form class="f" onsubmit={(e) => (e.preventDefault(), saveEnv())}>
			<label>Name<input bind:value={edit.name} maxlength="60" required /></label>
			<label
				>Group<select bind:value={edit.group}>
					{#each GROUPS as [g, label] (g)}<option value={g}>{label}</option>{/each}
				</select></label
			>
			<fieldset>
				<legend class="muted small">Spending in these categories comes out of it</legend>
				<div class="chips">
					{#each spendCats as c (c.id)}
						{@const on = edit.cats.includes(c.id)}
						<button
							type="button"
							class="chip"
							aria-pressed={on}
							class:on
							onclick={() => (buzz('tap'), (edit!.cats = on ? edit!.cats.filter((x) => x !== c.id) : [...edit!.cats, c.id]))}>{c.name}</button
						>
					{/each}
				</div>
			</fieldset>
			<button class="primary" type="submit">Save</button>
			{#if edit.id}<button type="button" class="link danger" onclick={removeEnv}>Remove envelope</button>{/if}
		</form>
	</Sheet>
{/if}

<style>
	.month {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		margin-bottom: var(--s-3);
	}
	.sum {
		display: grid;
		gap: 6px;
	}
	.sum div {
		display: flex;
		justify-content: space-between;
	}
	.bad {
		color: var(--warn);
	}
	h2 {
		margin: var(--s-4) 0 var(--s-2);
		font-size: 14px;
		text-transform: uppercase;
		letter-spacing: 0.06em;
		color: var(--muted);
	}
	.env {
		display: grid;
		grid-template-columns: 1fr auto;
		gap: 4px var(--s-3);
		padding: var(--s-2) 0;
	}
	.top {
		display: grid;
		text-align: left;
		min-width: 0;
	}
	.name {
		font-weight: 650;
	}
	.cats {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.amt {
		display: grid;
		justify-items: end;
	}
	.bar {
		grid-column: 1 / -1;
		height: 5px;
		border-radius: 3px;
		background: var(--surface);
		overflow: hidden;
	}
	.bar i {
		display: block;
		height: 100%;
		background: var(--accent, var(--fg));
	}
	.bar i.over {
		background: var(--warn);
	}
	.f {
		display: grid;
		gap: var(--s-3);
	}
	.f label {
		display: grid;
		gap: 4px;
	}
	fieldset {
		border: 0;
		padding: 0;
		margin: 0;
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin-top: 6px;
	}
	.chip.on {
		background: var(--fg);
		color: var(--bg);
	}
</style>
