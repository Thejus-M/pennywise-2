<script lang="ts">
	// Trips: plan a journey with a budget; every payment in its dates joins it by itself. The page lists the
	// trip on now (with money left per day), the ones coming up, and the past ones. A trip opens on its own
	// page (/trips/<id>). Trip spending is kept out of everyday spending and shown as one figure.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { press } from '#lib/motion.ts';
	import Header from '#lib/sections/Header.svelte';
	import PlanSheet from '#lib/trips/PlanSheet.svelte';
	import { budgetBar, rangeLabel, whenLabel } from '#lib/trips/trips.ts';

	const year = new Date().getFullYear();
	const all = $derived<any[]>(store.trips);
	const now = $derived(all.filter((t) => t.status === 'now'));
	const coming = $derived(all.filter((t) => t.status === 'planned').sort((a, b) => a.start.localeCompare(b.start)));
	const past = $derived(all.filter((t) => t.status === 'done'));
	const r = (n: number) => '₹' + M.formatGrouped(Math.round(Math.abs(Number(n) || 0)));
	let planning = $state(false);
	const open = (id: string) => goto(`/trips/${id}`);
</script>

<svelte:head><title>Trips · pennywise</title></svelte:head>

<main class="page" class:wide={store.wide}>
	{#if !store.wide}<Header back />{/if}
	<header class="top">
		<div>
			<h1>Trips</h1>
			<p class="lead">Payments in a trip's dates join it by themselves. Trips stay out of everyday spending.</p>
		</div>
		{#if all.length}<button class="btn primary" use:press onclick={() => (planning = true)}>Plan a trip</button>{/if}
	</header>

	{#if all.length === 0}
		<section class="card empty">
			<div class="plane" aria-hidden="true">✈</div>
			<h2>Keep a trip's spending together</h2>
			<ol>
				<li><b>Name it and pick the dates.</b> Add a budget if you like.</li>
				<li><b>Payments in those dates join by themselves,</b> from every account.</li>
				<li><b>Take out what was not for the trip,</b> and add tickets or hotels paid before.</li>
			</ol>
			<button class="btn primary big" use:press onclick={() => (planning = true)}>Plan a trip</button>
		</section>
	{/if}

	{#each now as t (t.id)}
		{@const b = budgetBar(t.total, t.budget)}
		<button class="card hero" use:press onclick={() => open(t.id)}>
			<span class="tag on">On a trip now</span>
			<span class="hname">✈ {t.name}{#if t.place}<span class="place">&nbsp;· {t.place}</span>{/if}</span>
			<span class="sub">{whenLabel(t)} · {rangeLabel(t.start, t.end, year)}</span>
			<span class="spent"><b>{r(t.total)}</b>{#if t.budget}<span class="of"> of {r(t.budget)}</span>{/if}</span>
			{#if t.budget}
				<span class="bar {b.tone}"><span style="width:{b.pct * 100}%"></span></span>
				<span class="left {b.tone}">
					{#if t.overBudget}{r(-t.left)} over budget
					{:else}{r(t.left)} left · about <b>{r(t.perDayLeft)} a day</b> for {t.daysLeft} {t.daysLeft === 1 ? 'day' : 'days'}{/if}
				</span>
			{:else}
				<span class="left">{r(t.perDaySpent)} a day so far · <u>set a budget</u></span>
			{/if}
		</button>
	{/each}

	{#if coming.length}
		<h2 class="grp">Coming up</h2>
		<ul class="list">
			{#each coming as t (t.id)}
				<li>
					<button class="row" use:press onclick={() => open(t.id)}>
						<span class="ic" aria-hidden="true">✈</span>
						<span class="nm">{t.name}<span class="sub">{#if t.place}{t.place} · {/if}{rangeLabel(t.start, t.end, year)} · {whenLabel(t)}</span></span>
						<span class="fig">{t.budget ? r(t.budget) : ''}<span class="sub">{t.budget ? 'budget' : 'no budget yet'}</span></span>
					</button>
				</li>
			{/each}
		</ul>
	{/if}

	{#if past.length}
		<h2 class="grp">Past trips</h2>
		<ul class="list">
			{#each past as t (t.id)}
				<li>
					<button class="row" use:press onclick={() => open(t.id)}>
						<span class="ic done" aria-hidden="true">✈</span>
						<span class="nm">{t.name}<span class="sub">{#if t.place}{t.place} · {/if}{rangeLabel(t.start, t.end, year)} · {t.count} {t.count === 1 ? 'payment' : 'payments'}</span></span>
						<span class="fig">{r(t.total)}{#if t.budget}<span class="sub" class:over={t.overBudget}>{t.overBudget ? r(-t.left) + ' over' : r(t.left) + ' under'}</span>{/if}</span>
					</button>
				</li>
			{/each}
		</ul>
	{/if}
</main>

{#if planning}<PlanSheet onclose={() => (planning = false)} onsaved={open} />{/if}

<style>
	.page.wide { padding-right: 28px; box-sizing: border-box; max-width: 900px; }
	.page:not(.wide) { padding: 0 12px 24px; box-sizing: border-box; }
	.top { display: flex; justify-content: space-between; align-items: flex-end; gap: 16px; padding-top: 16px; }
	h1 { margin: 0; font-size: 24px; }
	.lead { margin: 4px 0 0; color: var(--dim-2); font-size: 13px; max-width: 52ch; }
	.card { padding: 16px; margin-top: 16px; }
	.empty { display: grid; justify-items: start; gap: 12px; padding: 24px; }
	.plane { font-size: 28px; width: 52px; height: 52px; display: grid; place-items: center; border-radius: var(--r-lg); background: var(--accent-container); color: var(--accent-text); }
	.empty h2 { margin: 0; font-size: 18px; }
	.empty ol { margin: 0; padding-left: 20px; display: grid; gap: 6px; color: var(--dim-1); font-size: 14px; }
	.empty b { color: var(--fg); font-weight: 600; }
	.hero { display: grid; gap: 6px; width: 100%; border: 0; text-align: left; color: var(--fg); font: inherit; cursor: pointer; background: var(--surface); border-radius: var(--radius-card, 14px); transition: background 120ms; }
	.hero:hover { background: var(--raised); }
	.tag { justify-self: start; padding: 2px 8px; border-radius: var(--r-sm); font-size: 11px; font-weight: 700; }
	.tag.on { background: var(--accent-container); color: var(--accent-text); }
	.hname { font-size: 20px; font-weight: 700; }
	.place { color: var(--dim-2); font-weight: 400; }
	.sub { display: block; color: var(--dim-2); font-size: 12px; font-weight: 400; }
	.spent b { font-size: 28px; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
	.of { color: var(--dim-2); font-size: 15px; }
	.bar { height: 8px; border-radius: var(--r-xs); background: var(--track); overflow: hidden; }
	.bar span { display: block; height: 100%; border-radius: var(--r-xs); background: var(--credit); transition: width 400ms var(--ease-out); }
	.bar.near span { background: var(--pending); }
	.bar.over span { background: var(--debit); }
	.left { font-size: 13px; color: var(--dim-1); }
	.left.over { color: var(--debit); }
	.left b { color: var(--fg); }
	.grp { margin: 24px 0 8px; font-size: 13px; color: var(--dim-1); }
	.list { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
	.row { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 12px; width: 100%; min-height: 60px; padding: 8px 14px; border: 0; border-radius: var(--r-lg); background: var(--surface); color: var(--fg); font: inherit; text-align: left; cursor: pointer; transition: background 120ms; }
	.row:hover { background: var(--raised); }
	.ic { display: grid; place-items: center; width: 36px; height: 36px; border-radius: var(--r-md); background: var(--accent-container); color: var(--accent-text); }
	.ic.done { background: var(--chip); color: var(--dim-1); }
	.nm { display: grid; min-width: 0; font-weight: 600; font-size: 14px; }
	.fig { display: grid; justify-items: end; font-family: var(--mono); font-weight: 700; font-size: 14px; }
	.fig .sub { font-family: var(--font, inherit); }
	.over { color: var(--debit); }
	.btn { height: 40px; padding: 0 18px; border: 0; border-radius: var(--r-lg); background: var(--chip); color: var(--fg); font: inherit; font-size: 13px; font-weight: 700; cursor: pointer; white-space: nowrap; }
	.btn.primary { background: var(--accent-container); color: var(--accent-text); }
	.btn.big { height: 46px; padding: 0 24px; font-size: 14px; }
	@media (max-width: 899px) {
		.top { flex-direction: column; align-items: stretch; gap: 12px; }
		.top .btn { width: 100%; height: 46px; }
		.hname { font-size: 18px; }
		.spent b { font-size: 28px; }
		.row { min-height: 64px; padding: 8px 12px; }
		.nm { overflow: hidden; }
		.nm, .nm .sub { white-space: nowrap; text-overflow: ellipsis; overflow: hidden; }
		.fig { white-space: nowrap; }
	}
</style>
