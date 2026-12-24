<script lang="ts">
	// One trip, phone first. Three tabs: Overview (money and categories), Payments (the trip's payments as
	// normal rows; Select to take some out; + Add for tickets and bookings paid earlier), Rules (what never
	// counts in a trip). On wide screens all three show side by side. The tab lives in the URL (?tab=).
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { press, rise, glide } from '#lib/motion.ts';
	import Sheet from '#lib/split/Sheet.svelte';
	import PlanSheet from '#lib/trips/PlanSheet.svelte';
	import PickRow from '#lib/trips/PickRow.svelte';
	import TxnRow from '#lib/sections/TxnRow.svelte';
	import RowPanel from '#lib/sections/RowPanel.svelte';
	import { addDays, budgetBar, paymentsIn, rangeLabel, whenLabel } from '#lib/trips/trips.ts';

	const id = $derived(String(page.params.id));
	const t = $derived<any>(store.trips.find((x: any) => x.id === id) ?? null);
	const year = new Date().getFullYear();
	const r = (n: number) => '₹' + M.formatGrouped(Math.round(Math.abs(Number(n) || 0)));
	const nameOf = (x: any) => M.transactionDisplayName(x, store.merchantNames);
	const colorOf = (name: string) => store.categories.find((c: any) => c.name === name)?.color || 'var(--dim-4)';

	// ---- tabs (phone); wide screens show everything
	type Tab = 'overview' | 'payments' | 'rules';
	const tab = $derived<Tab>((['overview', 'payments', 'rules'].includes(page.url.searchParams.get('tab') ?? '') ? page.url.searchParams.get('tab') : 'overview') as Tab);
	function go(next: Tab, cat = '') {
		catFilter = cat;
		selecting = false;
		const u = new URL(page.url.href);
		if (next === 'overview') u.searchParams.delete('tab');
		else u.searchParams.set('tab', next);
		goto(u, { replaceState: true });
		window.scrollTo({ top: 0 });
	}
	const show = (x: Tab) => store.wide || tab === x;

	// ---- payments
	let catFilter = $state('');
	const rows = $derived<any[]>(t ? store.transactions.filter((x: any) => x.tripId === t.id).sort((a: any, b: any) => b.date.localeCompare(a.date)) : []);
	const shown = $derived(catFilter ? rows.filter((x: any) => (x.category || 'Uncategorized') === catFilter) : rows);
	const days = $derived.by(() => {
		const m = new Map<string, any[]>();
		for (const x of shown) m.set(x.date, [...(m.get(x.date) ?? []), x]);
		return [...m.entries()];
	});
	const leftIds = $derived(new Set<string>((t?.leftOut ?? []).map((o: any) => o.id)));
	const notCounted = $derived<any[]>(t ? paymentsIn(store.transactions, t.start, t.end).filter((x: any) => x.tripId == null && !leftIds.has(x.id)) : []);
	const leftOut = $derived<any[]>((t?.leftOut ?? []).map((o: any) => ({ ...store.transactions.find((x: any) => x.id === o.id), reason: o.reason })).filter((x: any) => x.id));
	let showOut = $state(false);
	let showLeft = $state(false);
	const tripCats = $derived((t?.byCategory ?? []).filter((c: any) => c.kind === 'trip'));
	const alsoCats = $derived((t?.byCategory ?? []).filter((c: any) => c.kind !== 'trip'));
	const current = $derived(store.wide && store.openId ? (rows.find((x: any) => x.id === store.openId) ?? null) : null);
	const b = $derived(t ? budgetBar(t.total, t.budget) : { pct: 0, tone: 'none' as const });
	const outside = (x: any) => t && (x.date < t.start || x.date > t.end);

	// select to take out (several at once)
	let selecting = $state(false);
	let chosen = $state<Record<string, boolean>>({});
	const nChosen = $derived(Object.values(chosen).filter(Boolean).length);
	async function takeOut() {
		const [trip, ids] = [t.id, Object.keys(chosen).filter((k) => chosen[k])];
		chosen = {};
		selecting = false;
		for (const x of ids) await store.removeFromTrip(trip, x);
		store.toast(`Took ${ids.length === 1 ? 'a payment' : ids.length + ' payments'} out of the trip.`, '', undefined, 'trip', async () => {
			for (const x of ids) await store.addToTrip(trip, x);
		});
	}

	// ---- rules: categories that never count
	let addingNever = $state(false);
	const allCats = $derived([...new Set<string>(store.transactions.map((x: any) => x.category).filter(Boolean))].sort());

	// ---- add payments: 6 months before, 2 weeks after; a search looks at every date
	let adding = $state(false);
	let q = $state('');
	let quick = $state('');
	let picked = $state<Record<string, boolean>>({});
	const QUICK = [['', 'All'], ['Travel', 'Travel'], ['Transport', 'Transport'], ['Food Out', 'Food'], ['Entertainment', 'Fun'], ['Shopping', 'Shopping']];
	const never = $derived(new Set<string>(store.tripNever.map((c: string) => c.toLowerCase())));
	const around = $derived.by(() => {
		if (!t || !adding) return [];
		const lo = addDays(t.start, -183), hi = addDays(t.end, 14);
		const s = q.trim().toLowerCase();
		const num = Number(s.replace(/[₹,\s]/g, ''));
		return store.transactions
			.filter((x: any) => x.amount < 0 && !x.transferId && !x.transferSelf && x.refundOf === undefined && !x.recurring && !never.has(String(x.category || '').toLowerCase()))
			.filter((x: any) => x.tripId == null || (x.tripId === t.id && picked[x.id]))
			.filter((x: any) => (s ? true : x.date >= lo && x.date <= hi) && !(x.date >= t.start && x.date <= t.end && !picked[x.id]))
			.filter((x: any) => !quick || x.category === quick)
			.filter((x: any) => !s || nameOf(x).toLowerCase().includes(s) || String(x.category || '').toLowerCase().includes(s)
				|| String(x.merchant || '').toLowerCase().includes(s) || String(store.txnNotes[x.id] || '').toLowerCase().includes(s)
				|| (Number.isFinite(num) && num > 0 && Math.abs(Math.abs(x.amount) - num) < 1))
			.sort((a: any, b2: any) => b2.date.localeCompare(a.date))
			.slice(0, 150);
	});
	const aroundByMonth = $derived.by(() => {
		const m = new Map<string, any[]>();
		for (const x of around) m.set(x.date.slice(0, 7), [...(m.get(x.date.slice(0, 7)) ?? []), x]);
		return [...m.entries()];
	});
	const nPicked = $derived(Object.values(picked).filter(Boolean).length);
	function pickToggle(x: any, on: boolean) {
		picked = { ...picked, [x.id]: on };
		if (on) store.addToTrip(t.id, x.id);
		else store.removeFromTrip(t.id, x.id);
	}
	const closeAdd = () => { adding = false; q = ''; quick = ''; picked = {}; };

	// ---- edit / delete
	let editing = $state(false);
	let menu = $state(false);
	let menuEl = $state<HTMLElement>();
	const away = (e: Event) => {
		if (menu && !(e.target instanceof Node && menuEl?.contains(e.target))) menu = false;
	};
	const esc = (e: KeyboardEvent) => {
		if (e.key === 'Escape' && menu) { menu = false; menuEl?.querySelector('button')?.focus(); }
		else if (e.key === 'Escape' && selecting) { selecting = false; chosen = {}; }
	};
	let armDelete = $state(false);
	async function del() {
		if (!armDelete) { armDelete = true; setTimeout(() => (armDelete = false), 3000); return; }
		await store.deleteTrip(t.id);
		goto('/trips');
	}
</script>

<svelte:head><title>{t ? t.name : 'Trip'} · pennywise</title></svelte:head>

{#snippet tiles(list: any[])}
	<ul class="tiles">
		{#each list as c (c.category)}
			{@const cb = budgetBar(c.amount, c.budget)}
			<li>
				<button class="tile" use:press onclick={() => (store.wide ? (catFilter = catFilter === c.category ? '' : c.category) : go('payments', c.category))} class:on={store.wide && catFilter === c.category}>
					<span class="tn"><i style="background:{colorOf(c.category)}"></i>{c.category}</span>
					<span class="tv">{r(c.amount)}</span>
					{#if c.budget != null}
						<span class="tb {cb.tone}">of {r(c.budget)}</span>
						<span class="tbar"><span class={cb.tone} style="width:{cb.pct * 100}%"></span></span>
					{:else}
						<span class="tb">{Math.round((c.amount / Math.max(1, t.total)) * 100)}% of the trip</span>
						<span class="tbar"><span class="plain" style="width:{Math.min(100, (c.amount / Math.max(1, t.total)) * 100)}%; background:{colorOf(c.category)}"></span></span>
					{/if}
				</button>
			</li>
		{/each}
	</ul>
{/snippet}

<svelte:window onpointerdown={away} onkeydown={esc} />

<main class="page" class:wide={store.wide}>
	{#if !t}
		<p class="empty">{!store.snap ? 'Loading…' : store.failed.includes('trips') ? 'Your trips did not load.' : 'This trip is not there any more.'} <a href="/trips">All trips</a></p>
	{:else}
		<div class="sticky">
			<header class="top">
				<a class="icon-btn" href="/trips" aria-label="All trips"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg></a>
				<div class="ttl">
					<h1>✈ {t.name}</h1>
					<p class="meta">{#if t.place}{t.place}&nbsp;· {/if}{rangeLabel(t.start, t.end, year)} · {whenLabel(t)}</p>
				</div>
				<span class="status {t.status}">{t.status === 'now' ? 'On now' : t.status === 'planned' ? 'Planned' : 'Done'}</span>
				<div class="menu-wrap" bind:this={menuEl}>
					<button class="icon-btn" aria-label="More" aria-expanded={menu} onclick={() => (menu = !menu)}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 6h.01M12 12h.01M12 18h.01" /></svg></button>
					{#if menu}
						<div class="menu" role="menu">
							<button role="menuitem" onclick={() => { menu = false; editing = true; }}>Edit trip and budget</button>
							<button role="menuitem" class="danger" onclick={del}>{armDelete ? 'Tap again to delete' : 'Delete trip'}</button>
						</div>
					{/if}
				</div>
			</header>
			{#if !store.wide}
				<div class="tabs" role="tablist" aria-label="Trip" use:glide={{ active: 'button.on', radius: '10px' }}>
					<button role="tab" aria-selected={tab === 'overview'} class:on={tab === 'overview'} onclick={() => go('overview')}>Overview</button>
					<button role="tab" aria-selected={tab === 'payments'} class:on={tab === 'payments'} onclick={() => go('payments')}>Payments <span class="n">{rows.length}</span></button>
					<button role="tab" aria-selected={tab === 'rules'} class:on={tab === 'rules'} onclick={() => go('rules')}>Rules</button>
				</div>
			{/if}
		</div>

		<div class="cols">
			<div class="col">
				{#if show('overview')}
					<!-- money -->
					<section in:rise={{ y: 6, duration: 200 }} class="card spentcard">
						<span class="lbl">My spend</span>
						<div class="big"><b>{r(t.total)}</b>{#if t.budget}<span class="of">of {r(t.budget)}</span>{/if}</div>
						{#if t.budget}
							<div class="bar {b.tone}"><span style="width:{b.pct * 100}%"></span></div>
							<p class="line {b.tone}">
								{#if t.overBudget}<b>{r(-t.left)} over budget</b>
								{:else if t.status === 'now'}<b>{r(t.left)} left</b> · about <b>{r(t.perDayLeft)}</b> a day for {t.daysLeft} {t.daysLeft === 1 ? 'day' : 'days'}
								{:else if t.status === 'planned'}<b>{r(t.left)} to spend</b> · about {r(t.perDayLeft)} a day
								{:else}<b>{r(t.left)} under budget</b>{/if}
							</p>
						{:else}
							<p class="line">{t.total ? `${r(t.perDaySpent)} a day` : 'Nothing spent yet'} · <button class="link" onclick={() => (editing = true)}>Set a budget</button></p>
						{/if}
						{#if t.friends > 0}<p class="line"><b>{r(t.friends)}</b> more was for friends (split payments)</p>{/if}
					</section>

					{#if t.byCategory.length}
						<section class="card">
							<div class="head"><h2>Trip costs</h2><button class="link" onclick={() => (editing = true)}>Budgets</button></div>
							{#if tripCats.length}{@render tiles(tripCats)}{:else}<p class="hint">No travel, stay or food yet.</p>{/if}
							{#if alsoCats.length}
								<div class="head also"><h2>Also bought on the trip <span class="n">{r(t.alsoTotal)}</span></h2></div>
								<p class="hint">Counted in the trip, not travel costs. Take any out that were not for the trip.</p>
								{@render tiles(alsoCats)}
							{/if}
						</section>
					{:else}
						<section class="card empty-card">
							<p>{t.status === 'planned' ? 'Payments on the trip dates will join as they happen.' : 'No payments yet.'}</p>
							<button class="btn primary" use:press onclick={() => (adding = true)}>Add tickets or bookings</button>
						</section>
					{/if}
				{/if}

				{#if show('rules')}
					<section in:rise={{ y: 6, duration: 200 }} class="card">
						<div class="head"><h2>Never counted in trips</h2><button class="link" onclick={() => (addingNever = !addingNever)}>{addingNever ? 'Done' : 'Change'}</button></div>
						<p class="hint">Payments in the trip dates join it by themselves, except these. You can still add any payment by hand.</p>
						<div class="nchips">
							{#each store.tripNever as c (c)}
								<span class="nchip">{c}{#if addingNever}<button aria-label="Count {c} in trips again" onclick={() => store.setTripNever(c, false)}>×</button>{/if}</span>
							{/each}
							{#if !store.snap?.tripCountsRecurring}<span class="nchip">Recurring payments{#if addingNever}<button aria-label="Count recurring payments in trips again" onclick={() => store.setTripRecurring(true)}>×</button>{/if}</span>{/if}
							{#if addingNever}
								<select onchange={(e) => { const v = e.currentTarget.value; if (v === 'recurring:') store.setTripRecurring(false); else if (v) store.setTripNever(v, true); e.currentTarget.value = ''; }} aria-label="Add a category">
									<option value="">+ Add a category</option>
									{#if store.snap?.tripCountsRecurring}<option value="recurring:">Recurring payments</option>{/if}
									{#each allCats.filter((c) => !store.tripNever.some((n) => n.toLowerCase() === c.toLowerCase())) as c (c)}<option value={c}>{c}</option>{/each}
								</select>
							{/if}
						</div>
						{#if leftOut.length}
							<button class="link quiet" onclick={() => (showLeft = !showLeft)}>{showLeft ? 'Hide' : 'Show'} the {leftOut.length} left out in these dates</button>
							{#if showLeft}
								{#each leftOut as x (x.id)}<PickRow t={x} checked={false} onchange={(on) => on && store.addToTrip(t.id, x.id)} />{/each}
							{/if}
						{/if}
					</section>
				{/if}
			</div>

			{#if show('payments')}
				<div class="col pay-col" class:with-side={!!current}>
					<section in:rise={{ y: 6, duration: 200 }} class="card">
						<div class="head">
							<h2>Payments <span class="n">{shown.length}{catFilter ? ' · ' + catFilter : ''}</span></h2>
							<span class="acts">
								{#if rows.length}<button class="link" onclick={() => { selecting = !selecting; chosen = {}; }}>{selecting ? 'Cancel' : 'Select'}</button>{/if}
								{#if store.wide}<button class="btn" use:press onclick={() => (adding = true)}>Add payments</button>{/if}
							</span>
						</div>
						{#if catFilter}<button class="fchip" onclick={() => (catFilter = '')}>{catFilter} ×</button>{/if}
						{#if rows.length === 0}
							<p class="hint">{t.status === 'planned' ? 'Payments on the trip dates will show up here as they happen.' : 'No payments in these dates yet.'} Tickets or hotels paid earlier? Tap <b>+ Add</b>.</p>
						{/if}
						{#each days as [day, list] (day)}
							<h3 class="day">{M.dateGroupLabel(day, store.today)}</h3>
							{#each list as x (x.id)}
								<div class="trow" class:sel={selecting}>
									{#if selecting}<label class="chk"><input type="checkbox" checked={!!chosen[x.id]} onchange={(e) => (chosen = { ...chosen, [x.id]: e.currentTarget.checked })} aria-label="Select {nameOf(x)}" /></label>{/if}
									<div class="tr-main"><TxnRow t={x} onTrip mark={outside(x) ? 'added by you' : ''} /></div>
								</div>
							{/each}
						{/each}
						{#if notCounted.length}
							<button class="link quiet" onclick={() => (showOut = !showOut)}>{showOut ? 'Hide' : 'Show'} {notCounted.length} more in these dates</button>
							{#if showOut}
								<p class="outnote">Not counted: recurring payments, transfers, categories that stay out of trips, and what you took out. Tick one to add it.</p>
								{#each notCounted as x (x.id)}<PickRow t={x} checked={false} onchange={(on) => on && store.addToTrip(t.id, x.id)} />{/each}
							{/if}
						{/if}
					</section>
					{#if current}
						<aside class="card sidepanel">{#key current.id + (store.editId ?? '')}<RowPanel t={current} side />{/key}</aside>
					{/if}
				</div>
			{/if}
		</div>

		<!-- one action at hand -->
		{#if show('payments')}
			{#if selecting}
				<div class="dock">
					<span>{nChosen ? `${nChosen} selected` : 'Tap the ones that were not for the trip'}</span>
					<button class="btn danger" disabled={!nChosen} onclick={takeOut}>Take out</button>
				</div>
			{:else if !store.wide}
				<button class="fab" use:press onclick={() => (adding = true)} aria-label="Add payments"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>Add</button>
			{/if}
		{/if}
	{/if}
</main>

{#if editing && t}<PlanSheet trip={t} onclose={() => (editing = false)} />{/if}

{#if adding && t}
	<Sheet title="Add payments" sub="Tickets, hotels, bookings paid before or after the trip" onclose={closeAdd}>
		<div class="addtop">
			<input class="search" type="search" placeholder="Search every payment: name, ₹, note" bind:value={q} aria-label="Search payments" />
			<div class="qchips">
				{#each QUICK as [v, label] (v)}<button class:on={quick === v} onclick={() => (quick = v)}>{label}</button>{/each}
			</div>
			<p class="hint">{q.trim() ? `Matches from every date (${around.length}${around.length === 150 ? '+' : ''}).` : '6 months before the trip and 2 weeks after. Search to look further back.'}</p>
		</div>
		{#each aroundByMonth as [month, list] (month)}
			<h3 class="day">{M.monthLabel(month)}</h3>
			{#each list as x (x.id)}<PickRow t={x} checked={!!picked[x.id]} onchange={(on) => pickToggle(x, on)} />{/each}
		{/each}
		{#if around.length === 0}<p class="hint">Nothing found. Investments, rent and recurring payments are not listed.</p>{/if}
		{#snippet foot()}<span class="grow">{nPicked ? `${nPicked} added to ${t.name}` : 'Tap a payment to add it'}</span><button class="btn primary" onclick={closeAdd}>Done</button>{/snippet}
	</Sheet>
{/if}

<style>
	.outnote { margin: 0 0 8px; color: var(--dim-2); font-size: 13px; }
	.page.wide { padding: 8px var(--page-pad) 96px; box-sizing: border-box; max-width: 1240px; }
	.page:not(.wide) { padding: 0 12px 96px; box-sizing: border-box; }
	svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
	.empty { color: var(--dim-2); padding: 24px 0; }

	/* header + tabs stay at the top while scrolling */
	.sticky { position: sticky; top: 0; z-index: 20; margin: 0 -12px; padding: 0 12px; background: var(--bg); }
	.wide .sticky { position: static; margin: 0; padding: 0; }
	.top { display: flex; align-items: center; gap: 10px; padding: 12px 0 8px; }
	.ttl { flex: 1; min-width: 0; }
	h1 { margin: 0; font-size: 20px; line-height: 1.2; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.meta { margin: 2px 0 0; color: var(--dim-2); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.status { flex: none; padding: 3px 10px; border-radius: var(--r-pill); font-size: 12px; font-weight: 700; background: var(--chip); color: var(--dim-1); }
	.status.now { background: var(--accent-container); color: var(--accent-text); }
	.icon-btn { display: grid; place-items: center; width: 44px; height: 44px; border: 0; border-radius: var(--r-md); background: var(--chip); color: var(--fg); cursor: pointer; flex: none; }
	.wide .icon-btn { width: 38px; height: 38px; }
	.menu-wrap { position: relative; }
	.menu { position: absolute; right: 0; top: 50px; z-index: 30; display: grid; min-width: 220px; padding: 6px; border-radius: var(--r-lg); background: var(--raised); box-shadow: 0 12px 40px rgb(0 0 0 / .45), 0 2px 8px rgb(0 0 0 / .3); }
	.menu button { height: 44px; padding: 0 12px; border: 0; border-radius: var(--r-md); background: none; color: var(--fg); font: inherit; font-size: 14px; text-align: left; cursor: pointer; }
	.menu button:hover { background: var(--fill-hover); }
	.danger { color: var(--debit) !important; }
	.tabs { display: flex; gap: 2px; padding: 3px; margin-bottom: 8px; border-radius: var(--r-md); background: var(--chip); }
	.tabs button { flex: 1; height: 38px; border: 0; border-radius: var(--r-md); background: none; color: var(--dim-1); font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
	.tabs button { position: relative; z-index: 1; }
	.tabs button.on { color: var(--fg); }
	.tabs { --glide-bg: var(--surface); }
	.tabs .n { color: var(--dim-3); font-weight: 400; }

	.cols { display: grid; gap: 12px; }
	.wide .cols { grid-template-columns: minmax(320px, 400px) minmax(0, 1fr); align-items: start; }
	.col { display: grid; gap: 12px; align-content: start; min-width: 0; }
	.pay-col.with-side { grid-template-columns: minmax(0, 1fr) 360px; align-items: start; }
	.card { padding: 14px 16px; }
	.head { display: flex; justify-content: space-between; align-items: center; gap: 10px; min-height: 36px; }
	.head.also { margin-top: 14px; padding-top: 10px; border-top: 1px solid var(--sep); }
	h2 { margin: 0; font-size: 13px; color: var(--dim-1); }
	.n { color: var(--dim-3); font-weight: 400; }
	.acts { display: flex; align-items: center; gap: 14px; }
	.hint { color: var(--dim-2); font-size: 13px; margin: 6px 0; }

	.spentcard { display: grid; gap: 6px; }
	.lbl { color: var(--dim-3); font-size: 12px; font-weight: 600; }
	.big { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 10px; }
	.big b { font-size: 30px; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
	.of { color: var(--dim-2); font-size: 14px; }
	.bar { height: 10px; border-radius: 5px; background: var(--track); overflow: hidden; }
	.bar span { display: block; height: 100%; border-radius: 5px; background: var(--credit); transition: width 400ms var(--ease-out); }
	.bar.near span { background: var(--pending); }
	.bar.over span { background: var(--debit); }
	.line { margin: 0; font-size: 13px; color: var(--dim-1); }
	.line b { color: var(--fg); }
	.line.over b { color: var(--debit); }
	.empty-card { display: grid; gap: 10px; justify-items: start; }
	.empty-card p { margin: 0; color: var(--dim-1); }

	/* category tiles: two per row on the phone */
	.tiles { list-style: none; margin: 6px 0 0; padding: 0; display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
	.tile { display: grid; gap: 4px; width: 100%; min-height: 76px; padding: 10px 12px; border: 0; border-radius: var(--r-lg); background: var(--sunken); color: var(--fg); font: inherit; text-align: left; cursor: pointer; transition: background 120ms; }
	.tile:hover { background: var(--fill-hover); }
	.tile.on { background: var(--row-selected); }
	.tn { display: flex; align-items: center; gap: 6px; font-size: 12px; font-weight: 600; color: var(--dim-1); overflow: hidden; white-space: nowrap; text-overflow: ellipsis; }
	.tn i { flex: none; width: 8px; height: 8px; border-radius: 50%; }
	.tv { font-size: 18px; font-weight: 700; letter-spacing: -0.01em; font-variant-numeric: tabular-nums; }
	.tb { font-size: 11px; color: var(--dim-2); }
	.tb.over { color: var(--debit); }
	.tbar { height: 4px; border-radius: 2px; background: var(--track); overflow: hidden; }
	.tbar span { display: block; height: 100%; border-radius: 2px; background: var(--credit); }
	.tbar span.near { background: var(--pending); }
	.tbar span.over { background: var(--debit); }

	/* payments */
	.day { margin: 14px 0 2px; font-size: 12px; color: var(--dim-2); font-weight: 600; }
	.trow { display: grid; grid-template-columns: minmax(0, 1fr); }
	.trow.sel { grid-template-columns: auto minmax(0, 1fr); align-items: center; gap: 4px; }
	.chk { display: grid; place-items: center; width: 40px; height: 52px; cursor: pointer; }
	.chk input { width: 20px; height: 20px; margin: 0; accent-color: var(--debit); }
	.tr-main { min-width: 0; position: relative; }
	.fchip { height: 30px; padding: 0 12px; margin: 4px 0; border: 0; border-radius: var(--r-pill); background: var(--accent-container); color: var(--accent-text); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
	.sidepanel { position: sticky; top: 16px; max-height: calc(100vh - 32px); overflow: auto; }

	/* rules */
	.nchips { display: flex; flex-wrap: wrap; gap: 6px; margin: 6px 0; align-items: center; }
	.nchip { display: inline-flex; align-items: center; gap: 4px; height: 30px; padding: 0 10px; border-radius: var(--r-pill); background: var(--chip); font-size: 12px; font-weight: 600; }
	.nchip button { border: 0; background: none; color: var(--dim-2); font-size: 15px; cursor: pointer; padding: 0 0 0 4px; }
	.nchips select { height: 32px; padding: 0 10px; border: 0; border-radius: var(--r-pill); background: var(--accent-container); color: var(--accent-text); font: inherit; font-size: 12px; font-weight: 600; }

	/* phone actions */
	.fab { position: fixed; z-index: 25; right: 16px; bottom: calc(var(--tabbar-h, 72px) + 16px); display: inline-flex; align-items: center; gap: 6px; height: 52px; padding: 0 20px 0 16px; border: 0; border-radius: var(--r-lg); background: var(--accent-container); color: var(--accent-text); font: inherit; font-size: 15px; font-weight: 700; box-shadow: 0 8px 24px rgb(0 0 0 / .4); cursor: pointer; }
	.dock { position: fixed; z-index: 25; left: 12px; right: 12px; bottom: calc(var(--tabbar-h, 72px) + 12px); display: flex; align-items: center; justify-content: space-between; gap: 10px; padding: 8px 8px 8px 16px; border-radius: var(--r-lg); background: var(--raised); box-shadow: 0 12px 40px rgb(0 0 0 / .45); font-size: 13px; color: var(--dim-1); }

	.wide .dock { left: auto; right: 28px; bottom: 20px; min-width: 380px; }
	/* A narrow window: the open payment lies over the list, not beside it. */
	@media (min-width: 900px) and (max-width: 1279px) {
		.pay-col.with-side { grid-template-columns: minmax(0, 1fr); }
		.sidepanel { position: fixed; z-index: 30; top: 0; right: 0; bottom: 0; width: 400px; max-height: none; border-radius: 0; box-shadow: var(--elev); }
	}

	/* add sheet */
	.addtop { position: sticky; top: -4px; z-index: 2; margin: 0 -20px; padding: 4px 20px 6px; background: var(--raised); }
	.search { width: 100%; box-sizing: border-box; height: 44px; padding: 0 14px; border: 0; border-radius: var(--r-pill); background: var(--surface); color: var(--fg); font: inherit; font-size: 15px; }
	.search:focus { outline: none; box-shadow: 0 0 0 2px var(--focus); }
	.qchips { display: flex; gap: 6px; margin-top: 8px; overflow-x: auto; scrollbar-width: none; }
	.qchips button { flex: none; height: 32px; padding: 0 12px; border: 0; border-radius: var(--r-pill); background: var(--chip); color: var(--fg); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
	.qchips button.on { background: var(--accent-container); color: var(--accent-text); }

	.link { border: 0; background: none; padding: 0; color: var(--accent); font: inherit; font-size: 13px; font-weight: 700; cursor: pointer; min-height: 36px; }
	.link.quiet { margin-top: 10px; color: var(--dim-2); font-weight: 600; }
	.btn { height: 40px; padding: 0 16px; border: 0; border-radius: var(--r-lg); background: var(--chip); color: var(--fg); font: inherit; font-size: 13px; font-weight: 700; cursor: pointer; }
	.btn.primary { background: var(--accent-container); color: var(--accent-text); }
	.btn.danger { background: var(--debit-container); }
	.btn:disabled { opacity: .45; }
	.grow { flex: 1; align-self: center; color: var(--dim-2); font-size: 12px; }
	@media (max-width: 899px) { .btn { height: 44px; } }
</style>
