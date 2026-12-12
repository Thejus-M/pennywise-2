<!-- Trips (the widget's trips): payments in a trip's dates join it by
     themselves; take one out, or never count a category on a trip. -->
<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import { app } from '#lib/session.svelte.ts';
	import { buzz } from '#lib/haptics.ts';
	import { categoryLabel, ledger, run } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { dayLabel } from '#lib/dates.ts';
	import Sheet from '#lib/Sheet.svelte';

	type TT = { id: string; booked_on: string; amount_minor: number; text: string; category_id: string | null; how: 'date' | 'add' | 'remove' };
	type Trip = {
		id: string; name: string; place: string | null; start_on: string; end_on: string; budget_minor: number | null;
		note: string | null; spent_minor: number; by_category: [string, number][]; txns: TT[];
	};

	let trips = $state<Trip[] | null>(null);
	let never = $state<string[]>([]);
	let error = $state('');
	let openId = $state<string | null>(null);
	let form = $state<{ id?: string; name: string; place: string; start_on: string; end_on: string; budget: string } | null>(null);

	async function load() {
		try {
			const r = await api<{ trips: Trip[]; never: string[] }>('/views/trips');
			trips = r.trips;
			never = r.never;
		} catch (e) {
			error = message(e);
		}
	}
	$effect(() => {
		void ledger.seq;
		if (!app.locked) load();
	});

	function edit(t?: Trip) {
		buzz('tap');
		form = t
			? { id: t.id, name: t.name, place: t.place ?? '', start_on: t.start_on, end_on: t.end_on, budget: t.budget_minor ? String(t.budget_minor / 100) : '' }
			: { name: '', place: '', start_on: '', end_on: '', budget: '' };
	}
	async function save() {
		if (!form) return;
		const f = { name: form.name, place: form.place || null, start_on: form.start_on, end_on: form.end_on, budget_minor: form.budget ? Math.round(Number(form.budget.replace(/[,₹\s]/g, '')) * 100) || null : null };
		try {
			if (form.id) await run('trip.update', { id: form.id, ...f }, 'Trip saved');
			else await run('trip.add', f, 'Trip added');
			form = null;
		} catch (e) {
			error = message(e);
		}
	}
	async function remove(t: Trip) {
		await run('trip.remove', { id: t.id }, 'Trip removed');
		form = null;
	}
	async function toggle(t: Trip, x: TT) {
		buzz('tap');
		const mode = x.how === 'remove' ? 'auto' : x.how === 'add' ? 'auto' : 'remove';
		await run('trip.member', { trip_id: t.id, txn_id: x.id, mode }, mode === 'remove' ? 'Not for this trip' : 'Back on the trip');
	}
	async function neverCat(c: string) {
		await run('trip.never', { category_id: c, never: true }, 'This category no longer joins trips');
	}
</script>

<svelte:head><title>Trips · Pennywise</title></svelte:head>

<h1>Trips</h1>
<p class="lead">Name a trip and give its dates: every payment in those dates joins it, counted apart from everyday spending.</p>
{#if error}<p class="err">{error}</p>{/if}
<button class="primary" onclick={() => edit()}>+ New trip</button>

{#if trips === null}
	<p class="muted">Loading…</p>
{:else if !trips.length}
	<section class="card empty"><p>No trips yet.</p></section>
{:else}
	{#each trips as t (t.id)}
		{@const pct = t.budget_minor ? Math.min(100, Math.round((t.spent_minor / t.budget_minor) * 100)) : null}
		<section class="card trip">
			<button class="head" aria-expanded={openId === t.id} onclick={() => ((openId = openId === t.id ? null : t.id), buzz('tap'))}>
				<span class="main">
					<span class="name">✈ {t.name}</span>
					<span class="muted small">{dayLabel(t.start_on)} – {dayLabel(t.end_on)}{t.place ? ` · ${t.place}` : ''}</span>
				</span>
				<span class="num">{inr(t.spent_minor)}{#if t.budget_minor}<span class="muted small"> of {inr(t.budget_minor)}</span>{/if}</span>
			</button>
			{#if pct !== null}<div class="bar"><i style:width="{pct}%" class:over={t.spent_minor > (t.budget_minor ?? 0)}></i></div>{/if}
			{#if openId === t.id}
				<div class="cats">
					{#each t.by_category as [c, v] (c)}
						<span class="chip">{categoryLabel(c) || 'No category'} {inr(v)}{#if c && !never.includes(c)}<button class="x" title="Never count this category on a trip" onclick={() => neverCat(c)}>×</button>{/if}</span>
					{/each}
				</div>
				<ul class="txns">
					{#each t.txns as x (x.id)}
						<li class:out={x.how === 'remove'}>
							<button class="tick" aria-pressed={x.how !== 'remove'} onclick={() => toggle(t, x)}>{x.how === 'remove' ? '○' : '●'}</button>
							<span class="t"><span>{x.text}</span><span class="muted small">{dayLabel(x.booked_on)} · {categoryLabel(x.category_id) || 'No category'}{x.how === 'add' ? ' · added by hand' : ''}</span></span>
							<span class="num">{inr(-x.amount_minor)}</span>
						</li>
					{/each}
				</ul>
				<button class="link small" onclick={() => edit(t)}>Edit trip</button>
			{/if}
		</section>
	{/each}
{/if}

{#if form}
	<Sheet onclose={() => (form = null)} title={form.id ? 'Edit trip' : 'New trip'}>
		<form class="f" onsubmit={(e) => (e.preventDefault(), save())}>
			<label>Name<input bind:value={form.name} maxlength="80" required placeholder="Goa" /></label>
			<label>Place<input bind:value={form.place} maxlength="80" /></label>
			<label>From<input type="date" bind:value={form.start_on} required /></label>
			<label>To<input type="date" bind:value={form.end_on} required /></label>
			<label>Budget (optional)<input inputmode="decimal" bind:value={form.budget} placeholder="what you plan to spend" /></label>
			<button class="primary" type="submit">Save</button>
			{#if form.id}<button type="button" class="link danger" onclick={() => remove(trips!.find((x) => x.id === form!.id)!)}>Remove trip</button>{/if}
		</form>
	</Sheet>
{/if}

<style>
	.trip {
		margin-top: var(--s-3);
	}
	.head {
		display: flex;
		width: 100%;
		gap: var(--s-3);
		align-items: center;
		text-align: left;
	}
	.main {
		display: grid;
		flex: 1;
		min-width: 0;
	}
	.name {
		font-weight: 700;
	}
	.bar {
		height: 6px;
		border-radius: 3px;
		background: var(--surface);
		margin-top: var(--s-2);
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
	.cats {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		margin: var(--s-3) 0;
	}
	.x {
		margin-left: 4px;
	}
	.txns {
		list-style: none;
		padding: 0;
		display: grid;
		gap: 8px;
	}
	.txns li {
		display: flex;
		gap: var(--s-2);
		align-items: center;
	}
	.txns li.out {
		opacity: 0.5;
	}
	.t {
		display: grid;
		flex: 1;
		min-width: 0;
	}
	.t > span:first-child {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.f {
		display: grid;
		gap: var(--s-3);
	}
	.f label {
		display: grid;
		gap: 4px;
	}
</style>
