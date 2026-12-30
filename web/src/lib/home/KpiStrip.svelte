<script lang="ts">
	// The month in eight figures (Miller: one glance, no more than 7 ± 2),
	// with the month switcher at the left. Numbers count to new values.
	import { store, M } from '#lib/store.svelte.ts';
	import { creditTone, isMonth, periodIsNow, periodSummary, shiftYm, spentToDay } from '#lib/insights.ts';
	import { countUp, firstTime } from '#lib/motion.ts';
	import PeriodSwitch from './PeriodSwitch.svelte';

	/** `now` off: only the four figures of the period (the page has its own switch). */
	let { now = true }: { now?: boolean } = $props();

	const ym = $derived(store.homeMonth);
	// Motion: tiles rise in one by one the first time; a new period counts every figure to its new value.
	const intro = firstTime('kpi-strip');
	const isNow = $derived(periodIsNow(ym, store.today));
	const ms = $derived(periodSummary(store.transactions, ym));
	const day = $derived(isNow ? Number(store.today.slice(8, 10)) : 31);
	const prev = $derived(!isMonth(ym) ? 0 : spentToDay(store.transactions, shiftYm(ym, -1), day));
	const pace = $derived(prev > 0 ? (ms.spent - prev) / prev : null);
	const cash = $derived(store.balances.filter((b: any) => b.accountType !== 'credit').reduce((s: number, b: any) => s + (b.balance || 0), 0));
	const used = $derived(store.creditTotal?.percent ?? 0);
	const r = (n: number) => '₹' + M.formatGrouped(Math.abs(n));
	const pct = (n: number) => Math.round(n) + '%';
</script>

<header class="strip" class:four={!now}>
	{#if now}<div class="month"><PeriodSwitch /></div>{/if}
	<div style="--i: 0" class:stagger-in={intro} class="kpi main">
		<span class="label">Spent</span>
		<span class="v" use:countUp={{ value: ms.spent, format: r }}></span>
		{#if isNow && store.dataAge?.old}<span class="sub old">{store.dataAge.text}</span>
		{:else if pace !== null && ms.spent > 0}<span class="sub" class:up={pace > 0.05} class:down={pace < -0.05} title={isNow ? 'Compared with last month up to the same day' : ''}>{pace > 0 ? '+' : ''}{Math.round(pace * 100)}% vs last month</span>{/if}
	</div>
	<div style="--i: 1" class:stagger-in={intro} class="kpi">
		<span class="label">Money in</span>
		<span class="v credit" use:countUp={{ value: ms.income, format: r }}></span>
	</div>
	<div style="--i: 2" class:stagger-in={intro} class="kpi">
		<span class="label">Net</span>
		<span class="v" class:credit={ms.net >= 0} class:debit={ms.net < 0} use:countUp={{ value: ms.net, format: (n) => (n < 0 ? '-' : '+') + r(n) }}></span>
	</div>
	<div style="--i: 3" class:stagger-in={intro} class="kpi">
		<span class="label">Refunded</span>
		<span class="v" use:countUp={{ value: ms.refunded, format: r }}></span>
		<span class="sub" title="A refund is neither money in nor spending: it and the refunded part of its purchase are left out">not counted</span>
	</div>
	{#if now}
	<a style="--i: 4" class:stagger-in={intro} class="kpi link lift-on-hover" href="/bills">
		<span class="label">To pay</span>
		<span class="v" class:debit={store.billsDue > 0} use:countUp={{ value: store.billsDue, format: (n) => (store.billsUnknown ? '–' : r(n)) }}></span>
		<span class="sub"><span class="num">{store.billsUnknown ? '–' : r(store.billsNext)}</span> in the next bills</span>
	</a>
	<a style="--i: 5" class:stagger-in={intro} class="kpi link lift-on-hover" href="/bills">
		<span class="label">Credit used</span>
		<span class="v" class:debit={used >= 50} class:pending={used >= 30 && used < 50}>{pct(used)}</span>
		<span class="meter"><span class="grow-x" style="width: {Math.min(100, used)}%; background: {creditTone(used)}"></span><i class="tick" title="30%: keep it under this for the credit score"></i></span>
	</a>
	<a style="--i: 6" class:stagger-in={intro} class="kpi link lift-on-hover" href="/accounts">
		<span class="label">Cash in banks</span>
		<span class="v" use:countUp={{ value: cash, format: r }}></span>
	</a>
	<a style="--i: 7" class:stagger-in={intro} class="kpi link lift-on-hover" href="/transactions" title="Start a review run (R)" onclick={() => (store.toReview ? store.startReview() : store.showReview())}>
		<span class="label">To review</span>
		<span class="v not-money" class:accent={store.toReview > 0}>{store.toReview}</span>
		<span class="sub">{store.dupes.length ? `${store.dupes.length} possible cop${store.dupes.length > 1 ? 'ies' : 'y'}` : store.toReview ? 'rows to check' : 'all done'}</span>
	</a>
	{/if}
</header>

<style>
	.strip {
		position: relative;
		display: grid;
		grid-template-columns: auto repeat(8, minmax(0, 1fr));
		gap: 1px;
		border-radius: var(--r-lg);
		overflow: hidden;
		background: var(--sep);
	}
	.strip > * {
		background: var(--surface);
		padding: 10px 14px;
		min-width: 0;
	}
	.month {
		display: grid;
		align-content: center;
		padding: 6px 8px;
	}
	.kpi {
		display: grid;
		align-content: start;
		gap: 1px;
		text-decoration: none;
		color: inherit;
		transition: background-color var(--t-fast) var(--ease-out);
	}
	@media (hover: hover) { .kpi.link:hover {
		background: var(--raised);
	} }
	.label {
		font-size: 11px;
		font-weight: 600;
		color: var(--dim-3);
		white-space: nowrap;
	}
	.sub.old { color: var(--pending); }
	.v {
		font-size: 18px;
		font-weight: 700;
		font-variant-numeric: tabular-nums;
		letter-spacing: -0.02em;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.main .v {
		font-size: 20px;
	}
	.sub {
		font-size: 11px;
		color: var(--dim-2);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	/* Wraps instead of cutting the word (QA R1-14). */
	.sub.up {
		color: var(--debit);
	}
	.sub.down {
		color: var(--credit);
	}
	.meter .tick { position: absolute; left: 30%; top: 0; bottom: 0; width: 2px; border-radius: 1px; background: var(--fg); opacity: 0.55; }
	.meter {
		display: block;
		height: 4px;
		margin-top: 4px;
		border-radius: 2px;
		background: var(--track);
		overflow: hidden;
		position: relative;
	}
	.meter span {
		display: block;
		height: 100%;
		background: currentColor;
		color: var(--accent);
	}
	/* Under this, nine cells in one line cut the larger amounts. */
	@media (max-width: 1560px) {
		.strip {
			grid-template-columns: repeat(5, minmax(0, 1fr));
		}
		.month {
			grid-column: span 2;
		}
	}
	/* Phones (Insights page): two figures a row, the month switcher on top. */
	@media (max-width: 899px) {
		.strip {
			grid-template-columns: repeat(2, minmax(0, 1fr));
		}
		.month {
			grid-column: span 2;
		}
		.strip > * {
			padding: 12px 14px;
		}
	}
	@media (max-width: 359px) { .v, .main .v { font-size: 16px; } }
	.strip.four { grid-template-columns: repeat(2, minmax(0, 1fr)); }
	@media (min-width: 700px) { .strip.four { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
</style>
