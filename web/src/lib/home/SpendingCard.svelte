<script lang="ts">
	// Running spend through the month against last month, the daily bars,
	// and a heat strip of the days (bill due days marked). Hover a day for
	// its figures; click to see its transactions.
	import { goto } from '$app/navigation';
	import { untrack } from 'svelte';
	import { drawPath, firstTime, lerpArrays, quintOut, reduced } from '#lib/motion.ts';
	import SpendMonths from './SpendMonths.svelte';
	import Button from '#lib/ui/Button.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { periodRange, transfersOut, cumulative, dailySpend, daysInMonth, heatDays, isMonth, axisSteps, shortRupees, periodSummary, periodWords, shiftYm, usualPace, paceWords } from '#lib/insights.ts';

	// What the sum leaves out, with the way to see it.
	const ms = $derived(periodSummary(store.transactions, store.homeMonth));
	const moved = $derived(transfersOut(store.transactions, store.homeMonth));
	function showTransfers() {
		const [from, to] = periodRange(store.homeMonth);
		store.clearFilters();
		store.filter = M.filterWithPart(M.filterWithPeriod(store.filter, from, to), 'transfers', 'only');
		goto('/transactions');
	}
	const rupees = (v: number) => '₹' + M.formatGrouped(v);
	const W = 600;
	const H = 120;
	// FY mode: one bar per month of the financial year; a click opens that month.
	// a custom period shows the same bars, each month's part of the period
	const fy = $derived(!isMonth(store.homeMonth));
	const ym = $derived(fy ? store.today.slice(0, 7) : store.homeMonth);
	const isNow = $derived(ym === store.today.slice(0, 7));
	const lastDay = $derived(isNow ? Number(store.today.slice(8, 10)) : daysInMonth(ym));
	const days = $derived(dailySpend(store.transactions, ym));
	const run = $derived(cumulative(days).slice(0, lastDay));
	const prev = $derived(cumulative(dailySpend(store.transactions, shiftYm(ym, -1))));
	const n = $derived(days.length);
	const usual = $derived(usualPace(store.transactions, ym));
	const ideal = $derived(usual.pace);
	// One sentence says how the month goes.
	const verdict = $derived(ideal.length && run.length ? paceWords(run[run.length - 1], ideal[run.length - 1] ?? 0, rupees) : '');
	// Last month is a third line: only when asked for, and the device remembers it.
	let withLast = $state(typeof localStorage !== 'undefined' && localStorage.getItem('pw-last-month') === '1');
	function toggleLast() {
		withLast = !withLast;
		try { localStorage.setItem('pw-last-month', withLast ? '1' : '0'); } catch { /* private window */ }
	}
	const max = $derived(Math.max(1, ...run, ...(withLast ? prev.slice(0, n) : []), ...ideal));
	const dues = $derived(store.cardList.map((c: any) => c.dueDate).filter(Boolean));
	const heat = $derived(heatDays(store.transactions, ym, dues));
	// Motion (hero: the chart draws in, then morphs between months). The
	// drawn values (s*) follow the real ones with a 420 ms ease-out; the
	// tooltip always reads the real values.
	const intro = firstTime('spend-chart');
	let sRun = $state<number[]>([]);
	let sPrev = $state<number[]>([]);
	let sIdeal = $state<number[]>([]);
	let sMax = $state(1);
	let frame = 0;
	$effect(() => {
		const to = { run, prev: prev.slice(0, n), ideal, max };
		untrack(() => {
			cancelAnimationFrame(frame);
			if (reduced() || sRun.length === 0) {
				[sRun, sPrev, sIdeal, sMax] = [to.run, to.prev, to.ideal, to.max];
				return;
			}
			const from = { run: sRun, prev: sPrev, ideal: sIdeal, max: sMax };
			const start = performance.now();
			const step = (now: number) => {
				const t = quintOut(Math.min(1, (now - start) / 420));
				sRun = lerpArrays(from.run.length ? from.run : to.run, to.run, t);
				sPrev = lerpArrays(from.prev.length ? from.prev : to.prev, to.prev, t);
				sIdeal = to.ideal.length ? lerpArrays(from.ideal.length ? from.ideal : to.ideal, to.ideal, t) : [];
				sMax = from.max + (to.max - from.max) * t;
				if (t < 1) frame = requestAnimationFrame(step);
			};
			frame = requestAnimationFrame(step);
		});
	});
	$effect(() => () => cancelAnimationFrame(frame));
	const x = (i: number) => (i / Math.max(1, n - 1)) * W;
	const y = (v: number) => H - (v / Math.max(1, sMax)) * (H - 6);
	const line = (arr: number[]) => arr.map((v, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(v).toFixed(1)}`).join('');
	const area = $derived(sRun.length ? `${line(sRun)}L${x(sRun.length - 1)},${H}L0,${H}Z` : '');

	let hover = $state<number | null>(null);
	// A finger picks a day and it stays; "Open" below the chart shows its payments.
	let picked = $state(false);
	let svgEl = $state<SVGSVGElement>();
	function move(e: PointerEvent) {
		if (!svgEl) return;
		const b = svgEl.getBoundingClientRect();
		hover = Math.max(0, Math.min(n - 1, Math.round(((e.clientX - b.left) / b.width) * (n - 1))));
	}
	const dateOf = (i: number) => `${ym}-${String(i + 1).padStart(2, '0')}`;
	function open(i: number) {
		store.showDay(dateOf(i));
		goto('/transactions');
	}
	// Touch (QA R1-8): the day cells are narrow, so the first tap shows the
	// day and a second tap on the same day opens it. Mouse: one click.
	let armed = $state<number | null>(null);
	function tapDay(e: MouseEvent, i: number) {
		if (isNow && i + 1 > lastDay) {
			hover = i;
			armed = null; // QA R2-6: the next tap on a past day shows it first
			return;
		}
		const touch = (e as PointerEvent).pointerType === 'touch' || (!('pointerType' in e) && matchMedia('(pointer: coarse)').matches);
		if (touch && armed !== i) {
			armed = i;
			hover = i;
			picked = true;
			return;
		}
		armed = null;
		open(i);
	}
	// The strip is one Tab stop: the arrows move inside it, Enter opens the day.
	let strip = $state<HTMLElement>();
	let stop = $state<number | null>(null);
	const tabDay = $derived(Math.min(stop ?? lastDay - 1, n - 1));
	function stripKey(e: KeyboardEvent, i: number) {
		const to = { ArrowLeft: i - 1, ArrowRight: i + 1, Home: 0, End: lastDay - 1 }[e.key];
		if (to === undefined) return;
		e.preventDefault();
		(strip?.children[Math.max(0, Math.min(lastDay - 1, to))] as HTMLElement | undefined)?.focus();
	}
	const anyDue = $derived(heat.some((d) => d.due));
	const steps = $derived(axisSteps(max));
	const avg = $derived(run.length ? run[run.length - 1] / run.length : 0);
</script>

<section class="card" aria-labelledby="sp-title">
	<h2 class="card-title" id="sp-title">
		<span>Spending</span>
		{#if fy}<span class="legend">spend per month · pick a month to open it</span>{:else}<span class="legend" title={ideal.length ? `Usual month: ${rupees(ideal[n - 1])} (middle of the ${usual.months === 1 ? 'month' : usual.months + ' months'} before)` : ''}>
			<span class="sub">avg <span class="num">{rupees(avg)}</span>/day</span>
			<span class="key"><i class="inc"></i>money in</span> {#if anyDue}<span class="key"><i class="duem"></i>bill due</span> {/if}<span class="key"><i class="now"></i>this month</span> <button class="key" aria-pressed={withLast} onclick={toggleLast}><i class="last"></i>last month</button>{#if ideal.length} <span class="key"><i class="ideal"></i>usual{usual.months < 3 ? ` (from ${usual.months} ${usual.months === 1 ? 'month' : 'months'})` : ''}</span>{/if}
		</span>{/if}
	</h2>
	{#if fy}
		<SpendMonths {intro} />
	{:else}
	{#if verdict}<p class="verdict">{verdict}{isNow ? ` for ${M.formatDate(store.today)}` : ' for the month'}</p>{/if}
	<div class="chart" class:intro>
		<!-- Mouse extra: every day is also reachable through the heat strip buttons below. -->
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
		<svg
			bind:this={svgEl}
			viewBox="0 0 {W} {H}"
			preserveAspectRatio="none"
			role="img"
			aria-label="Spent {rupees(run[run.length - 1] ?? 0)} {periodWords(ym, store.today)}. {verdict}"
			onpointerdown={(e) => { if (e.pointerType === 'touch') { move(e); picked = true; } }}
			onpointermove={move}
			onpointerleave={(e) => e.pointerType !== 'touch' && ((hover = null), (picked = false))}
			onclick={() => !picked && hover !== null && hover < lastDay && open(hover)}
		>
			{#each steps as v (v)}<line x1="0" x2={W} y1={y(v)} y2={y(v)} class="grid" />{/each}
			{#if withLast}<path d={line(sPrev)} class="prev" />{/if}
			{#if sIdeal.length}<path d={line(sIdeal)} class="ideal" />{/if}
			<path d={area} class="area" />
			{#if intro}<path d={line(sRun)} class="run" use:drawPath={{ duration: 760 }} />{:else}<path d={line(sRun)} class="run" />{/if}
			{#if hover !== null}
				<line x1={x(hover)} x2={x(hover)} y1="0" y2={H} class="cursor" />
			{/if}
		</svg>
		{#each steps as v (v)}<span class="yl num" aria-hidden="true" style="top: {(y(v) / H) * 100}%">{shortRupees(v)}</span>{/each}
		{#if hover !== null && hover < run.length}
			<!-- Arcs: the dot rides the curve as the pointer moves. -->
			<span class="dot" style="left: {(hover / Math.max(1, n - 1)) * 100}%; top: {(y(sRun[hover] ?? run[hover]) / H) * 100}%"></span>
		{/if}
		{#if hover !== null}
			{@const px = (hover / Math.max(1, n - 1)) * 100}
			{@const py = hover < run.length ? y(run[hover]) / H : 1}
			<div class="tip" class:low={py < 0.5} class:flip={px > 55} style="left: {px}%">
				<b>{M.formatDate(dateOf(hover))}</b>
				<span>day <span class="num">{rupees(days[hover] ?? 0)}</span></span>
				{#if heat[hover]?.income > 0}<span class="credit">in <span class="num">+{rupees(heat[hover].income)}</span></span>{/if}
				{#if hover < run.length}<span>so far <span class="num">{rupees(run[hover])}</span></span>{/if}
				{#if withLast}<span class="dim">last month <span class="num">{rupees(prev[hover] ?? prev[prev.length - 1] ?? 0)}</span></span>{/if}
				{#if ideal.length}<span class="dim">usual <span class="num">{rupees(ideal[hover] ?? 0)}</span></span>{/if}
			</div>
		{/if}
	</div>
	<div class="xl" aria-hidden="true">{#each [0, 7, 14, 21, 28].filter((i) => i < n) as i (i)}<span style="left: {(i / Math.max(1, n - 1)) * 100}%">{i + 1}</span>{/each}</div>
	<div class="heat" class:intro role="group" aria-label="Spend per day; the arrow keys go from day to day" bind:this={strip}>
		{#each heat as d (d.day)}
			<button
				style="--i: {d.day}"
				class="cell l{d.level}"
				class:due={d.due}
				class:income={d.income > 0}
				class:future={isNow && d.day > lastDay}
				title="{M.formatDate(d.date)}: {rupees(d.spend)}{d.income > 0 ? ' · in +' + rupees(d.income) : ''}{d.due ? ' · bill due' : ''}"
				aria-label="{M.formatDate(d.date)}, spent {rupees(d.spend)}{d.income > 0 ? ', money in ' + rupees(d.income) : ''}{d.due ? ', a card bill is due' : ''}"
				tabindex={d.day - 1 === tabDay ? 0 : -1}
				onkeydown={(e) => stripKey(e, d.day - 1)}
				onfocus={(e) => { stop = d.day - 1; if (e.currentTarget.matches(':focus-visible')) hover = stop; }}
				onblur={() => !picked && (hover = null)}
				data-armed={armed === d.day - 1 ? '' : undefined}
				onpointerenter={(e) => e.pointerType !== 'touch' && (hover = d.day - 1)}
				onpointerleave={(e) => e.pointerType !== 'touch' && (hover = null)}
				onclick={(e) => tapDay(e, d.day - 1)}
			></button>
		{/each}
	</div>
	{#if picked && hover !== null && hover < lastDay}<div class="go"><Button small kind="tonal" onclick={() => hover !== null && open(hover)}>Open {M.formatDate(dateOf(hover))}</Button></div>{/if}
	{/if}
	{#if moved > 0 || ms.trips > 0}
		<p class="out">Not in this sum: {#if moved > 0}<button class="hit" title="Money moved between your own accounts is not spending" onclick={showTransfers}><span class="num">{rupees(moved)}</span> moved between your accounts</button>{/if}{#if moved > 0 && ms.trips > 0}<span>and</span>{/if}{#if ms.trips > 0}<a class="hit" href="/trips" title="Trips are counted apart from everyday spending"><span class="num">{rupees(ms.trips)}</span> on trips</a>{/if}</p>
	{/if}
</section>

<style>
	.chart svg { touch-action: pan-y; }
	.go { margin-top: 8px; }
	button.key { position: relative; border: 0; background: none; color: inherit; font: inherit; padding: 4px 6px; border-radius: var(--r-sm); cursor: pointer; opacity: 0.6; text-decoration: line-through; }
	button.key::after { content: ''; position: absolute; inset: -10px 0; }
	button.key[aria-pressed='true'] { opacity: 1; text-decoration: none; }
	.verdict { margin: 0 0 8px; font-size: 14px; font-weight: 600; }
	.out { display: flex; flex-wrap: wrap; gap: 2px 6px; margin: 10px 0 0; color: var(--dim-2); font-size: 12px; }
	.out button, .out a { position: relative; padding: 0; color: var(--dim-1); font-size: inherit; text-decoration: underline; text-decoration-color: var(--border-normal); text-underline-offset: 3px; }
	.legend {
		display: flex;
		flex-wrap: wrap;
		justify-content: flex-end;
		align-items: center;
		gap: 6px;
		font-size: 11px;
		font-weight: 600;
		color: var(--dim-2);
	}
	/* A swatch never ends a line without its label (QA R2-18). */
	/* Phone: the title has its own line, the words for the lines stand under it from the left. */
	@media (max-width: 599px) {
		.card-title { flex-wrap: wrap; row-gap: 2px; }
		.legend { flex-basis: 100%; justify-content: flex-start; gap: 4px 12px; }
	}
	.legend .key {
		white-space: nowrap;
	}
	.legend .sub {
		margin-right: 8px;
	}
	.legend i {
		display: inline-block;
		width: 12px;
		height: 3px;
		border-radius: 2px;
		margin-left: 6px;
	}
	.legend .now {
		background: var(--accent);
	}
	.legend .last {
		background: var(--dim-4);
	}
	.legend .inc {
		width: 6px;
		height: 6px;
		border-radius: 50%;
		background: var(--credit);
	}
	.legend .duem {
		width: 6px;
		height: 6px;
		border-radius: 1px;
		rotate: 45deg;
		background: var(--pending);
	}
	.legend .ideal {
		height: 0;
		border-top: 2px dotted var(--dim-3);
		border-radius: 0;
	}
	.chart {
		position: relative;
	}
	/* Hero: the first time the chart is seen, the bars grow up from the
	   axis left to right, the running line draws itself (drawPath), and
	   the area and the reference lines fade in behind it. */
	@keyframes fade-late {
		from {
			opacity: 0;
		}
	}
	.intro .area {
		animation: fade-late 600ms var(--ease-out) 420ms both;
	}
	.intro .prev,
	.intro .ideal {
		animation: fade-late 500ms var(--ease-out) 260ms both;
	}
	.heat.intro .cell {
		animation: pw-rise 320ms var(--ease-out) both;
		animation-delay: calc(var(--i) * 12ms);
	}
	.ideal {
		fill: none;
		stroke: var(--dim-3);
		stroke-width: 1.5;
		stroke-dasharray: 1 4;
		stroke-linecap: round;
		vector-effect: non-scaling-stroke;
	}
	svg {
		display: block;
		width: 100%;
		height: 132px;
		cursor: crosshair;
		overflow: visible;
	}
	.run {
		fill: none;
		stroke: var(--accent);
		stroke-width: 2.25;
		vector-effect: non-scaling-stroke;
		stroke-linejoin: round;
	}
	.area {
		fill: rgb(var(--accent-rgb) / 0.12);
	}
	.prev {
		fill: none;
		stroke: var(--dim-4);
		stroke-width: 1.5;
		vector-effect: non-scaling-stroke;
	}
	.grid {
		stroke: var(--sep);
		stroke-width: 1;
		vector-effect: non-scaling-stroke;
	}
	/* The amount sits on its line, at the left where the month is still low. */
	.yl {
		position: absolute;
		left: 0;
		transform: translateY(-100%);
		font-size: 11px;
		line-height: 14px;
		color: var(--dim-3);
		pointer-events: none;
	}
	.xl {
		position: relative;
		height: 16px;
		margin-top: 4px;
		font-size: 11px;
		line-height: 16px;
		color: var(--dim-3);
	}
	.xl span {
		position: absolute;
		transform: translateX(-50%);
	}
	.xl span:first-child {
		transform: none;
	}
	.cursor {
		stroke: rgb(var(--fg-rgb) / 0.3);
		stroke-width: 1;
		vector-effect: non-scaling-stroke;
	}
	.dot {
		position: absolute;
		z-index: 3;
		width: 10px;
		height: 10px;
		margin: -5px 0 0 -5px;
		border-radius: 50%;
		background: var(--accent);
		box-shadow: 0 0 0 3px rgb(var(--accent-rgb) / 0.25);
		pointer-events: none;
		transition:
			left var(--t-fast) var(--ease-out),
			top var(--t-fast) var(--ease-out);
	}
	/* The tooltip sits beside the cursor, on the side away from the curve
	   point, so the dot on the curve stays visible. */
	.tip {
		position: absolute;
		top: 0;
		transform: translateX(14px);
		display: grid;
		gap: 1px;
		padding: 6px 10px;
		border-radius: var(--r-md);
		background: var(--raised);
		box-shadow: var(--elev);
		font-size: 12px;
		white-space: nowrap;
		pointer-events: none;
		z-index: 2;
	}
	.tip.flip {
		transform: translateX(calc(-100% - 14px));
	}
	.tip.low {
		top: auto;
		bottom: 0;
	}
	.tip .dim {
		color: var(--dim-2);
	}
	.heat {
		display: grid;
		grid-auto-flow: column;
		grid-auto-columns: 1fr;
		gap: 3px;
		margin-top: 12px;
	}
	.cell {
		height: 14px;
		border-radius: 3px;
		/* background-color only (never the shorthand): the shorthand would
		   reset background-clip, and on touch the cell draws inside a
		   44 px hit area (QA R2-3). */
		background-color: var(--track);
		position: relative;
		transition: transform var(--t-fast) var(--ease-settle);
	}
	@media (hover: hover) {
		.cell:hover {
			transform: scaleY(1.4);
		}
	}
	/* Touch: a 44 px tall hit area; the cell still draws 14 px. */
	@media (pointer: coarse) {
		.heat {
			margin-top: 0;
		}
		.cell {
			height: 44px;
			padding: 15px 0;
			background-clip: content-box;
		}
	}
	.cell.l1 {
		background-color: rgb(var(--accent-rgb) / 0.25);
	}
	.cell.l2 {
		background-color: rgb(var(--accent-rgb) / 0.45);
	}
	.cell.l3 {
		background-color: rgb(var(--accent-rgb) / 0.7);
	}
	.cell.l4 {
		background-color: var(--accent);
	}
	.cell.future {
		opacity: 0.35;
	}
	/* Money in: a small green tick above the day. */
	.cell.income::before {
		content: '';
		position: absolute;
		left: 50%;
		top: -6px;
		width: 4px;
		height: 4px;
		margin-left: -2px;
		border-radius: 50%;
		background: var(--credit);
	}
	.cell.due::after {
		content: '';
		position: absolute;
		left: 50%;
		bottom: -7px;
		width: 5px;
		height: 5px;
		margin-left: -2.5px;
		border-radius: 1px;
		rotate: 45deg;
		background: var(--pending);
	}
	@media (pointer: coarse) {
		/* After the rules above, so the dots sit next to the drawn cell. */
		.cell.income::before {
			top: 9px;
		}
		.cell.due::after {
			bottom: 9px;
		}
		.cell[data-armed] {
			background-color: var(--fg);
		}
	}
	.legend .key {
		display: inline-flex;
		align-items: center;
		gap: 5px;
	}
	.legend .key i {
		margin-left: 0;
	}
	@keyframes tip-in {
		from {
			opacity: 0;
			scale: 0.94;
		}
	}
	.tip {
		animation: tip-in var(--t-mid) var(--ease-out);
		transform-origin: left center;
		transition: left var(--t-fast) var(--ease-out);
	}
	.tip.flip {
		transform-origin: right center;
	}
</style>
