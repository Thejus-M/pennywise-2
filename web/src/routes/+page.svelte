<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import { addMonths, monthLabel, thisMonth, today } from '#lib/dates.ts';
	import PaceChart from '#lib/PaceChart.svelte';
	import BalanceLine from '#lib/BalanceLine.svelte';
	import { categoryLabel } from '#lib/ledger.svelte.ts';
	import { swipe } from '#lib/gestures.ts';
	import { ledger, type Account, type TxnRow } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { app } from '#lib/session.svelte.ts';
	import TxnList from '#lib/TxnList.svelte';
	import Logo from '#lib/Logo.svelte';
	import Fresh from '#lib/Fresh.svelte';
	import CatRing from '#lib/CatRing.svelte';
	import GapNote from '#lib/GapNote.svelte';
	import RecurringDue from '#lib/RecurringDue.svelte';
	import { heldCount } from '#lib/ledger.svelte.ts';
	import { buzz } from '#lib/haptics.ts';
	import { goto } from '$app/navigation';
	import { Tween } from 'svelte/motion';
	import { cubicOut } from 'svelte/easing';

	type CatTotal = { category_id: string | null; name: string; color: string | null; income_minor: number; expense_minor: number; moved_minor: number; n: number };
	type Overview = {
		month: {
			month: string;
			income_minor: number;
			expense_minor: number;
			refund_minor: number;
			essential_minor: number;
			discretionary_minor: number;
			moved_minor: number;
			unclassified_in_minor: number;
			n_txn: number;
			n_unclassified_in: number;
			n_uncategorised: number;
			categories: CatTotal[];
		};
		accounts: Account[];
		recent: TxnRow[];
		trips?: [string, number][];
		to_review: number;
		transfers_suggested: number;
		refunds_suggested: number;
		duplicates: number;
	};

	type Totals = { income_minor: number; spend_minor: number; moved_minor: number };
	type Top = { payee_id: string; name: string; minor: number; n: number };
	type Insights = {
		month: string;
		days: number;
		spend_by_day: number[];
		pace_by_day: number[];
		month_totals: Totals;
		fy: number;
		fy_totals: Totals;
		changed: { category_id: string; now_minor: number; usual_minor: number }[];
		top_payees: Top[];
		top_sources: Top[];
	};

	let month = $state(thisMonth());
	let data = $state<Overview | null>(null);
	let ins = $state<Insights | null>(null);
	let balances = $state<Record<string, [string, number][]>>({});
	let period = $state<'month' | 'fy'>('month');
	let catTab = $state<'spent' | 'changed'>('spent');
	let error = $state('');

	async function load(m: string) {
		try {
			const [r, i] = await Promise.all([
				api<Overview>(`/views/overview?month=${m}`),
				api<{ insights: Insights; balances: { account_id: string; points: [string, number][] }[] }>(
					`/views/insights?month=${m}&today=${today()}`
				)
			]);
			if (m === month) {
				data = r;
				ins = i.insights;
				balances = Object.fromEntries(i.balances.map((b) => [b.account_id, b.points]));
			}
		} catch (e) {
			error = message(e);
		}
	}

	$effect(() => {
		void ledger.seq;
		if (!app.locked) load(month);
	});

	const m = $derived(data?.month);

	// The one authored moment (DESIGN.md §8): the cover figure rolls to its new value.
	const reduce = typeof matchMedia !== 'undefined' && matchMedia('(prefers-reduced-motion: reduce)').matches;
	const figure = new Tween(0, { duration: reduce ? 0 : 320, easing: cubicOut });
	$effect(() => {
		if (m) figure.target = m.expense_minor;
	});

	function step(n: number) {
		const next = addMonths(month, n);
		if (next > thisMonth()) return;
		buzz('tap');
		month = next;
	}
	const saved = $derived(m ? m.income_minor - m.expense_minor : 0);
	const spend = $derived((m?.categories ?? []).filter((c) => c.expense_minor > 0));
	const maxSpend = $derived(Math.max(1, ...spend.map((c) => c.expense_minor)));
	const assets = $derived((data?.accounts ?? []).filter((a) => a.class === 'asset').reduce((s, a) => s + a.balance_minor, 0));
	const owed = $derived((data?.accounts ?? []).filter((a) => a.class === 'liability').reduce((s, a) => s + a.balance_minor, 0));
</script>

<header class="cover" use:swipe={{ left: () => step(1), right: () => step(-1) }}>
	<div class="topbar">
		<a class="brand" href="/" aria-label="Pennywise home"><Logo size={28} /><span>Pennywise</span></a>
		<button class="fetch" onclick={() => (buzz('tap'), goto('/banks?fetch=1'))}>
			<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v4h-4" /></svg>Fetch
		</button>
	</div>
	<div class="figure-row">
		<div>
			<div class="month-nav">
				<button class="icon" aria-label="Previous month" onclick={() => step(-1)}
					><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 6l-6 6 6 6" /></svg></button
				>
				<span>Spent in {monthLabel(month)}</span>
				{#if month < thisMonth()}
					<button class="icon" aria-label="Next month" onclick={() => step(1)}
						><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></button
					>
				{/if}
			</div>
			<div class="figure num" aria-live="polite">{m ? inr(Math.round(figure.current), { short: true }) : '—'}</div>
			{#if data?.trips?.length}
				{@const t = data.trips.reduce((a, x) => a + x[1], 0)}
				<a class="tripnote" href="/trips">✈ {inr(t, { short: true })} of it on {data.trips.map((x) => x[0]).join(', ')} · everyday {inr(Math.max(0, (m?.expense_minor ?? 0) - t), { short: true })}</a>
			{/if}
		</div>
		{#if m}
			<dl class="side num">
				<div><dt>In</dt><dd>{inr(m.income_minor, { short: true })}</dd></div>
				<div><dt>Left</dt><dd>{inr(saved, { short: true })}</dd></div>
			</dl>
		{/if}
	</div>
</header>

<div class="page">
	{#if error}<div class="error" role="alert">{error}</div>{/if}

	{#if data && data.accounts.length === 0}
		<section class="empty">
			<p class="empty-title" lang="hi">शुभ लाभ</p>
			<p class="empty-title">A fresh khata</p>
			<p class="muted">
				Add your SBI login once. The first fetch brings every payment the bank shows; later fetches add
				only the new ones.
			</p>
			<a class="button primary" href="/banks">Add your bank</a>
		</section>
	{:else if data && m}
		<div class="dash">
			<div class="col">
				{#if heldCount() > 0}
					<a class="review" href="/held">
						<span class="ring" aria-hidden="true">?</span>
						<span>
							<strong>{heldCount()} bank {heldCount() === 1 ? 'line needs' : 'lines need'} a look.</strong>
							<span class="muted">Each could be more than one payment. Say which.</span>
						</span>
						<span class="tag warn">{heldCount()}</span>
					</a>
				{/if}
				{#if data.duplicates > 0}
					<a class="review" href="/txns?dup=1">
						<span class="ring" aria-hidden="true">2×</span>
						<span>
							<strong>{data.duplicates} payments may be the same bank line twice.</strong>
							<span class="muted">Hide the copy or keep both.</span>
						</span>
						<span class="tag warn">{data.duplicates}</span>
					</a>
				{/if}
				{#if data.refunds_suggested > 0}
					<a class="review" href="/txns?refund=open">
						<span class="ring" aria-hidden="true">↩</span>
						<span>
							<strong>{data.refunds_suggested} {data.refunds_suggested === 1 ? 'payment looks' : 'payments look'} like a refund.</strong>
							<span class="muted">A refund is not income. Say which purchase it is for.</span>
						</span>
						<span class="tag warn">{data.refunds_suggested}</span>
					</a>
				{/if}
				{#if data.transfers_suggested > 0}
					<a class="review" href="/txns?transfer=suggested">
						<span class="ring" aria-hidden="true">⇄</span>
						<span>
							<strong>{data.transfers_suggested} {data.transfers_suggested === 1 ? 'payment looks' : 'payments look'} like a transfer.</strong>
							<span class="muted">A transfer is not spending. Say yes or no.</span>
						</span>
						<span class="tag warn">{data.transfers_suggested}</span>
					</a>
				{/if}
				{#if m.unclassified_in_minor > 0 || data.to_review > 0}
					<a class="review" href="/review">
						<span class="ring" aria-hidden="true">!</span>
						<span>
							{#if m.unclassified_in_minor > 0}
								<strong>{inr(m.unclassified_in_minor, { short: true })} came in and is not counted yet.</strong>
								<span class="muted">Say if it is income, a refund or a transfer.</span>
							{:else}
								<strong>{data.to_review} {data.to_review === 1 ? 'payment needs' : 'payments need'} a category.</strong>
								<span class="muted">Tap to go through them.</span>
							{/if}
						</span>
						<span class="tag warn">{data.to_review}</span>
					</a>
				{/if}

				<RecurringDue />

				<section class="latest">
					<div class="spread head">
						<h2>Latest payments</h2>
						<a href="/txns" class="hit">See all</a>
					</div>
					{#if data.recent.length}
						<TxnList rows={data.recent} />
					{:else}
						<p class="muted">No payments yet. Press Fetch to read them from your bank.</p>
					{/if}
				</section>
			</div>

			<div class="col">
				{#if ins}
					{@const t = period === 'month' ? ins.month_totals : ins.fy_totals}
					<section>
						<div class="spread head">
							<h2>{period === 'month' ? monthLabel(month) : `FY ${ins.fy}-${String((ins.fy + 1) % 100).padStart(2, '0')}`}</h2>
							<div class="seg" role="group" aria-label="Period">
								<button aria-pressed={period === 'month'} onclick={() => ((period = 'month'), buzz('tap'))}>Month</button>
								<button aria-pressed={period === 'fy'} onclick={() => ((period = 'fy'), buzz('tap'))}>FY</button>
							</div>
						</div>
						<dl class="kpis num">
							<div><dt>In</dt><dd class="in">{inr(t.income_minor, { short: true, sign: true })}</dd></div>
							<div><dt>Spent</dt><dd class="out">{inr(-t.spend_minor, { short: true })}</dd></div>
							<div><dt>Left</dt><dd>{inr(t.income_minor - t.spend_minor, { short: true })}</dd></div>
						</dl>
						{#if t.moved_minor !== 0}
							<p class="muted small">Excludes {inr(Math.abs(t.moved_minor), { short: true })} moved between your own accounts.</p>
						{/if}
					</section>
					{#if ins.spend_by_day.length}
						<section><PaceChart spend={ins.spend_by_day} pace={ins.pace_by_day} days={ins.days} month={ins.month} /></section>
					{/if}
				{/if}

				<section>
					<div class="spread head">
						<h2>Where it went</h2>
						<a href="/categories" class="hit">All categories</a>
					</div>
					{#if m.essential_minor + m.discretionary_minor > 0}
						<p class="muted small num split">Needs {inr(m.essential_minor, { short: true })} · Wants {inr(m.discretionary_minor, { short: true })}</p>
					{/if}
					<div class="seg wide" role="group" aria-label="Categories">
						<button aria-pressed={catTab === 'spent'} onclick={() => ((catTab = 'spent'), buzz('tap'))}>Spent</button>
						<button aria-pressed={catTab === 'changed'} onclick={() => ((catTab = 'changed'), buzz('tap'))}>Changed</button>
					</div>
					{#if catTab === 'changed'}
						{#if !ins?.changed.length}
							<p class="muted">Nothing to compare yet. This needs an earlier month.</p>
						{:else}
							<ul class="changed">
								{#each ins.changed as c (c.category_id)}
									{@const d = c.now_minor - c.usual_minor}
									<li>
										<a href="/txns?month={month}&category={c.category_id}">
											<CatRing id={c.category_id} size={34} />
											<span class="barbody">
												<span class="name">{categoryLabel(c.category_id)}</span>
												<span class="muted small num">{inr(c.now_minor, { short: true })} · usual {inr(c.usual_minor, { short: true })}</span>
											</span>
											<span class="delta num" class:up={d > 0}>{d > 0 ? '▲' : d < 0 ? '▼' : ''} {inr(Math.abs(d), { short: true })}</span>
										</a>
									</li>
								{/each}
							</ul>
						{/if}
					{:else if spend.length === 0}
						<p class="muted">No spending in {monthLabel(month)} yet.</p>
					{:else}
						<ul class="bars">
							{#each spend as c (c.category_id ?? 'none')}
								<li>
									<a href="/txns?month={month}{c.category_id ? `&category=${c.category_id}` : '&review=1'}">
										<CatRing id={c.category_id} size={34} />
										<span class="barbody">
											<span class="spread"><span>{c.name}</span><span class="amount num">{inr(c.expense_minor, { short: true })}</span></span>
											<span class="bar"><span style:width="{(c.expense_minor / maxSpend) * 100}%" style:--c={c.color ?? 'var(--muted)'}></span></span>
										</span>
									</a>
								</li>
							{/each}
						</ul>
					{/if}
					{#if m.moved_minor !== 0}
						<p class="muted small">Moved between your own accounts: {inr(Math.abs(m.moved_minor), { short: true })}. This is not spending.</p>
					{/if}
				</section>

				{#if ins && (ins.top_payees.length || ins.top_sources.length)}
					<section class="tops">
						{#each [{ title: 'Paid most to', list: ins.top_payees, sign: -1 }, { title: 'Money came from', list: ins.top_sources, sign: 1 }] as g (g.title)}
							{#if g.list.length}
								<div>
									<h2>{g.title}</h2>
									<ol>
										{#each g.list as p (p.payee_id)}
											<li>
												<a href="/payees?id={p.payee_id}" class="spread">
													<span class="name">{p.name} <span class="muted small">· {p.n}</span></span>
													<span class="num" class:in={g.sign > 0}>{inr(g.sign * p.minor, { short: true, sign: g.sign > 0 })}</span>
												</a>
											</li>
										{/each}
									</ol>
								</div>
							{/if}
						{/each}
					</section>
				{/if}

				<section>
					<div class="spread head">
						<h2>Accounts</h2>
						<a href="/accounts" class="hit">Manage</a>
					</div>
					<ul class="accounts">
						{#each data.accounts as a (a.id)}
							<li>
								<div class="spread">
									<span class="acct"><Fresh account={a.id} />{a.name}{a.last4 ? ` ••${a.last4}` : ''}</span>
									<span class="amount num" class:out={a.balance_minor < 0}>{inr(a.balance_minor)}</span>
								</div>
								<GapNote account={a} />
								{#if balances[a.id]}<BalanceLine points={balances[a.id]} />{/if}
							</li>
						{/each}
					</ul>
					<p class="muted small num">
						You have {inr(assets, { short: true })}{owed < 0 ? `. You owe ${inr(-owed, { short: true })}` : ''}.
					</p>
				</section>
			</div>
		</div>
	{:else if !error}
		<p class="muted">Loading…</p>
	{/if}
</div>

<style>
	.tripnote {
		display: block;
		margin-top: 4px;
		font-size: 13px;
		color: var(--muted);
		text-decoration: none;
	}
	.kpis {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: var(--s-2);
		margin: var(--s-2) 0 0;
	}
	.kpis div {
		display: grid;
		gap: 2px;
	}
	.kpis dt {
		color: var(--muted);
		font-size: 13px;
	}
	.kpis dd {
		margin: 0;
		font-size: 20px;
		font-weight: 700;
	}
	.kpis .in,
	.tops .in {
		color: var(--in);
	}
	.kpis .out {
		color: var(--out);
	}
	.seg.wide {
		margin: var(--s-2) 0;
	}
	.changed {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.changed a {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		min-height: 52px;
		color: inherit;
		text-decoration: none;
	}
	.changed .name {
		font-weight: 600;
	}
	.delta {
		font-weight: 700;
		color: var(--in);
	}
	.delta.up {
		color: var(--out);
	}
	.tops {
		display: grid;
		gap: var(--s-4);
	}
	.tops ol {
		list-style: none;
		margin: var(--s-1) 0 0;
		padding: 0;
	}
	.tops li a {
		min-height: 44px;
		align-items: center;
		color: inherit;
		text-decoration: none;
		border-bottom: 1px solid var(--line);
	}
	.tops .name {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.cover {
		position: relative;
		background: var(--cover);
		color: var(--on-cover);
		padding: calc(var(--s-2) + env(safe-area-inset-top)) var(--side) var(--s-5);
		touch-action: pan-y;
	}
	/* The gold string that ties the khata (DESIGN.md §4). */
	.cover::after {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		bottom: 0;
		height: 3px;
		background: repeating-linear-gradient(90deg, var(--cover-accent) 0 8px, transparent 8px 13px);
	}
	.topbar {
		display: flex;
		align-items: center;
		justify-content: space-between;
		min-height: 56px;
	}
	.brand {
		display: flex;
		align-items: center;
		gap: 9px;
		min-height: 44px;
		color: var(--on-cover);
		text-decoration: none;
		font-family: var(--brand);
		font-size: 21px;
		font-weight: 700;
	}
	@media (min-width: 900px) {
		/* The rail already carries the brand. */
		.brand {
			visibility: hidden;
		}
	}
	.fetch {
		background: var(--cover-accent);
		color: var(--on-cover-accent);
		min-height: 40px;
		padding: 0 var(--s-4) 0 var(--s-3);
		font-weight: 750;
	}
	.fetch svg {
		width: 18px;
		height: 18px;
		stroke-width: 2.4;
	}
	.figure-row {
		display: flex;
		justify-content: space-between;
		align-items: flex-end;
		gap: var(--s-3);
		margin-top: var(--s-2);
	}
	.month-nav {
		display: flex;
		align-items: center;
		margin-left: -12px;
		color: var(--on-cover-muted);
		font-size: var(--t-sm);
		font-weight: 650;
	}
	.month-nav .icon {
		color: var(--on-cover-muted);
		min-width: 36px;
	}
	.month-nav svg {
		width: 18px;
		height: 18px;
	}
	.figure {
		font-size: var(--t-figure);
		font-weight: 800;
		line-height: 1.05;
		letter-spacing: -0.02em;
	}
	.side {
		margin: 0 0 4px;
		display: grid;
		gap: 2px;
		text-align: right;
		font-size: var(--t-sm);
	}
	.side div {
		display: flex;
		justify-content: flex-end;
		gap: 6px;
	}
	.side dt {
		color: var(--on-cover-muted);
	}
	.side dd {
		margin: 0;
		font-weight: 700;
	}

	.page {
		max-width: 1120px;
		margin: 0 auto;
		padding: var(--s-2) var(--side) 0;
	}
	.dash {
		display: grid;
		gap: var(--s-4);
	}
	.col {
		display: grid;
		gap: var(--s-4);
		align-content: start;
		min-width: 0;
	}
	@media (min-width: 1024px) {
		.dash {
			grid-template-columns: 3fr 2fr;
			gap: var(--s-8);
		}
	}
	.head {
		margin-top: var(--s-4);
	}
	.head h2,
	.tops h2 {
		margin: 0;
		font-size: var(--t-md);
	}
	.split {
		margin: 0;
	}
	.review {
		display: flex;
		gap: var(--s-3);
		align-items: center;
		margin-top: var(--s-3);
		padding: var(--s-3);
		border-radius: var(--radius);
		background: var(--warn-bg);
		color: var(--fg);
		text-decoration: none;
	}
	.review > span:nth-child(2) {
		flex: 1;
		display: grid;
		font-size: var(--t-sm);
	}
	.review .ring {
		flex: none;
		display: grid;
		place-items: center;
		width: 32px;
		height: 32px;
		border-radius: 50%;
		background: var(--warn);
		color: var(--bg);
		font-weight: 800;
	}
	.review:active {
		transform: scale(0.98);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.bars {
		display: grid;
		gap: 2px;
		margin-top: var(--s-2);
	}
	.bars a {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		padding: var(--s-2) 0;
		color: var(--fg);
		text-decoration: none;
	}
	.bars a:active {
		background: var(--press);
	}
	.barbody {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 6px;
	}
	.bar {
		display: block;
		height: 6px;
		background: var(--surface);
		border-radius: 999px;
		overflow: hidden;
	}
	.bar span {
		display: block;
		height: 100%;
		border-radius: 999px;
		min-width: 4px;
		background: var(--c);
	}
	.accounts {
		margin-top: var(--s-2);
	}
	.accounts li {
		padding: var(--s-3) 0;
		border-bottom: 1px solid var(--line);
	}
	.acct {
		display: inline-flex;
		align-items: center;
		gap: var(--s-2);
	}
	.empty .button {
		margin-top: var(--s-3);
	}
	.empty-title[lang='hi'] {
		color: var(--accent-ink);
		font-size: var(--t-xl);
	}
</style>
