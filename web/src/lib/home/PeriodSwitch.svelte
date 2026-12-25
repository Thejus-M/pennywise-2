<script lang="ts">
	// The period every card goes by: a month, a financial year, or any first and last day.
	import { store } from '#lib/store.svelte.ts';
	import { fyOf, inPeriod, isFy, isMonth, isRange, periodIsNow, periodName, periodRange, quickPeriods, rangeOf, shiftPeriod } from '#lib/insights.ts';
	import { press, glide, rise, popIn } from '#lib/motion.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import RangeCalendar from '#lib/ui/RangeCalendar.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import { portal } from '#lib/portal.ts';

	const ym = $derived(store.homeMonth);
	// The name slides the way you moved.
	let dir = $state(0);
	let lastYm = '';
	$effect(() => {
		const now = ym;
		if (lastYm) dir = now > lastYm ? 1 : now < lastYm ? -1 : 0;
		lastYm = now;
	});
	const fy = $derived(isFy(ym));
	const range = $derived(isRange(ym));
	const isNow = $derived(periodIsNow(ym, store.today));
	// Before the first payment there is nothing to see. While only the newest payments are loaded, nobody knows it.
	const first = $derived(store.partial ? '' : store.transactions.reduce((m: string, t: any) => (!m || t.date < m ? t.date : m), ''));
	const start = $derived(!!first && periodRange(ym)[0] <= first);
	const thisOne = $derived(fy ? fyOf(store.today) : store.today.slice(0, 7));
	// Month ⇄ FY: the FY that holds the month; back to this month, or the
	// FY's last month when it is a past year.
	function toFy() {
		if (!fy) store.homeMonth = fyOf(periodRange(ym)[0]);
		calOpen = false;
	}
	function toMonth() {
		calOpen = false;
		if (isMonth(ym)) return;
		store.homeMonth = inPeriod(store.today, ym) ? store.today.slice(0, 7) : periodRange(ym)[1].slice(0, 7);
	}
	// Range: any first and last day (the same calendar as the filters)
	let calOpen = $state(false);
	let dFrom = $state('');
	let dTo = $state('');
	let rangeBtn = $state<HTMLElement>();
	let popAt = $state({ x: 0, y: 0 });
	function openRange() {
		[dFrom, dTo] = range ? periodRange(ym) : ['', ''];
		// Below the whole switch: the name of the period stays in view.
		const b = rangeBtn?.closest('.mname')?.getBoundingClientRect();
		if (b) popAt = { x: Math.max(8, Math.min(b.left, innerWidth - 340)), y: b.bottom + 8 };
		calOpen = !calOpen;
	}
	function setRange(f: string, t: string) {
		dFrom = f;
		dTo = t;
		if (f && t) store.homeMonth = rangeOf(f, t);
	}
	const navWord = $derived(fy ? 'year' : range ? 'period' : 'month');
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && calOpen) { calOpen = false; rangeBtn?.focus(); } }} />

<div class="period">
	<button class="nav hit" aria-label={'Previous ' + navWord} title={start ? 'No earlier payments' : undefined} disabled={start} use:press onclick={() => (store.homeMonth = shiftPeriod(ym, -1))}><Icon name="left" /></button>
	<div class="mname">
		<span class="seg" role="group" aria-label="Period" use:glide={{ active: 'button.on', radius: '8px' }}>
			<button class="hit" class:on={isMonth(ym)} aria-pressed={isMonth(ym)} onclick={toMonth}>Month</button>
			<button class="hit" class:on={fy} aria-pressed={fy} title="Financial year, April to March" onclick={toFy}>FY</button>
			<button class="hit" class:on={range} aria-pressed={range} aria-expanded={calOpen} title="Any first and last day" bind:this={rangeBtn} onclick={openRange}>Range</button>
		</span>
		<span class="title-wrap">{#key ym}<span class="title" in:rise={{ x: dir * 18, y: 0, duration: 300 }}>{periodName(ym)}</span>{/key}</span>
		{#if !isNow}<button class="now hit" onclick={() => { calOpen = false; store.homeMonth = thisOne; }}>Back to this {fy ? 'year' : 'month'}</button>{/if}
	</div>
	<button class="nav hit" aria-label={'Next ' + navWord} disabled={isNow} use:press onclick={() => (store.homeMonth = shiftPeriod(ym, 1))}><Icon name="right" /></button>
</div>
{#if calOpen}
	{#if store.wide}
		<button class="calscrim" aria-label="Close" use:portal={true} onclick={() => (calOpen = false)}></button>
		<div class="calpop" role="dialog" aria-label="Pick a period" use:portal={true} transition:popIn={{ duration: 180, scale: 0.96 }} style="left:{popAt.x}px; top:{popAt.y}px">
			<RangeCalendar from={dFrom} to={dTo} today={store.today} quick={quickPeriods(store.today)} onchange={setRange} ondone={() => (calOpen = false)} />
		</div>
	{:else}
		<Sheet title="Pick a period" sub="The first day, then the last" onclose={() => (calOpen = false)}>
			<RangeCalendar from={dFrom} to={dTo} today={store.today} quick={quickPeriods(store.today)} onchange={setRange} ondone={() => (calOpen = false)} />
		</Sheet>
	{/if}
{/if}

<style>
	:global(.calscrim) { position: fixed; inset: 0; z-index: var(--z-sheet); border: 0; background: transparent; }
	:global(.calpop) { position: fixed; z-index: calc(var(--z-sheet) + 1); padding: 14px; border-radius: var(--r-lg); background: var(--raised); box-shadow: 0 12px 32px rgb(0 0 0 / 0.3); width: 320px; }
	.period {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: 4px;
	}
	.mname {
		display: grid;
		min-width: 120px;
		text-align: center;
	}
	.title-wrap {
		display: grid;
		overflow: hidden;
	}
	.title-wrap > .title {
		grid-area: 1 / 1;
	}
	.title {
		font-size: 15px;
		font-weight: 700;
	}
	.now { justify-self: center; padding: 2px 8px; color: var(--accent-text); font-size: 12.5px; font-weight: 600; }
	.seg {
		display: inline-flex;
		justify-content: center;
		gap: 2px;
	}
	.seg button {
		padding: 1px 8px;
		border-radius: var(--r-sm);
		font-size: 11px;
		font-weight: 600;
		color: var(--dim-3);
	}
	.seg button.on {
		color: var(--accent-text);
		transition: color var(--t-mid) var(--ease-out);
	}
	@media (max-width: 899px) {
		.seg button {
			padding: 6px 12px;
			font-size: 13px;
		}
	}
	.nav {
		width: 28px;
		height: 28px;
		border-radius: var(--r-sm);
		display: grid;
		place-items: center;
		color: var(--dim-1);
	}
	@media (hover: hover) { .nav:hover:not(:disabled) {
		background: var(--fill-hover);
	} }
	.nav:disabled {
		opacity: 0.3;
	}
	@media (max-width: 899px) {
		.period { justify-content: space-between; }
		.nav { width: 44px; height: 44px; }
	}
</style>
