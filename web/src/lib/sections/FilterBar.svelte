<script lang="ts">
	import { portal } from '#lib/portal.ts';
	import { modal } from '#lib/modal.ts';
	import { fyOf, periodRange } from '#lib/insights.ts';
	import { popIn, quintOut } from '#lib/motion.ts';
	import { flip } from 'svelte/animate';
	import CategoryList from './CategoryList.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import RangeCalendar from '#lib/ui/RangeCalendar.svelte';
	import { untrack } from 'svelte';
	// Search + Filter toggle, the active-chip row, and the filter panel.
	// FEATURES §9 (Tracked reads Reviewed for normal users, ROADMAP 2.2).
	import { store, M } from '#lib/store.svelte.ts';
	import Chip from '#lib/ui/Chip.svelte';
	import AccountStrip from './AccountStrip.svelte';
	import ShowFilters from './ShowFilters.svelte';
	import AmountFilter from './AmountFilter.svelte';
	import KindFilter from './KindFilter.svelte';
	import { kindList, MORE_PARTS } from '#lib/more-filters.ts';

	// showCount: false where the page prints the row count itself (QA R2-2).
	let { searchEl = $bindable(), showCount = true }: { searchEl?: HTMLInputElement; showCount?: boolean } = $props();

	let q = $state(store.filter.q ?? '');
	let timer: ReturnType<typeof setTimeout> | undefined;
	function onSearch() {
		clearTimeout(timer);
		timer = setTimeout(() => {
			timer = undefined;
			store.search(q);
		}, 150);
	}
	// The search text can change from outside (a link with ?q=, Clear all).
	// Follow it, except while a typed change is still waiting to go in.
	$effect(() => {
		const fq = store.filter.q ?? '';
		untrack(() => {
			if (timer === undefined && fq !== q) q = fq;
		});
	});
	let panelOpen = $state(false);
	const active = $derived(store.filterCount);

	type Tab = 'date' | 'kind' | 'show' | 'accounts' | 'amount' | 'category';
	const TABS: { id: Tab; name: string }[] = [
		{ id: 'date', name: 'Date' },
		{ id: 'kind', name: 'Type' },
		{ id: 'category', name: 'Category' },
		{ id: 'show', name: 'Show' },
		{ id: 'accounts', name: 'Accounts' },
		{ id: 'amount', name: 'Amount' }
	];
	let tab = $state<Tab>('date');
	const SHOW_PARTS = ['dir', 'tracked', 'transfers', 'pending', 'bill', 'refund', 'ai', ...MORE_PARTS.map((p) => p.part)];
	/** A dot on a tab whose group has a value. */
	function tabSet(t: Tab): boolean {
		const f = store.filter;
		if (t === 'date') return !!((f.month && !store.oneMonth) || f.from || f.to);
		if (t === 'kind') return kindList(f.kinds).length > 0;
		if (t === 'show') return SHOW_PARTS.some((p) => (f[p] || 'any') !== 'any');
		if (t === 'accounts') return f.accounts.length > 0;
		if (t === 'amount') return f.min != null || f.max != null;
		return store.picks.length > 0;
	}

	const monthLabel = $derived(
		store.filter.month === '30d' ? 'Last 30 days' : store.filter.month ? M.monthLabel(store.filter.month) : 'All months'
	);
	function stepMonth(d: number) {
		const b = store.filterBounds;
		const cur = store.filter.month && store.filter.month !== '30d' ? store.filter.month : store.today.slice(0, 7);
		const next = M.shiftMonth(cur, d);
		if (b?.firstMonth && next < b.firstMonth) return;
		if (b?.lastMonth && next > b.lastMonth) return;
		store.setFilterPart('month', next);
	}
	const thisMonth = $derived(store.today.slice(0, 7));

	const chipText = (c: any) =>
		String(c.label ?? c.text ?? '')
			.replace(/^Tracked$/, 'Reviewed')
			.replace(/^Not tracked$/, 'Not reviewed');

	function keys(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			if (q) {
				q = '';
				store.search('');
			} else if (panelOpen) panelOpen = false;
		}
	}
	// Periods like the widget: this/last FY, or any From–To.
	let periodOpen = $state(false);
	const lastFy = $derived(`FY-${Number(fyOf(store.today).slice(3)) - 1}`);
	const isFyRange = (f: any, fy: string) => f.from === periodRange(fy)[0] && f.to === periodRange(fy)[1];
	const isCustom = $derived(!store.filter.month && !!(store.filter.from || store.filter.to) && !isFyRange(store.filter, fyOf(store.today)) && !isFyRange(store.filter, lastFy));
	const periodText = $derived((store.filter.from ? M.formatDate(store.filter.from) : '…') + ' – ' + (store.filter.to ? M.formatDate(store.filter.to) : '…'));
</script>

<svelte:window onkeydown={(e) => { if (e.key === 'Escape' && panelOpen && !e.defaultPrevented) panelOpen = false; }} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="bar" onkeydown={keys} role="search">
	<label class="search">
		<span class="sr-only">Search</span>
		<svg class="glyph" viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4.5 4.5" /></svg>
		<input
			bind:this={searchEl}
			bind:value={q}
			oninput={onSearch}
			onkeydown={(e) => {
				if (e.key === 'Enter') {
					clearTimeout(timer);
					store.search(q);
					(document.querySelector('[data-row]') as HTMLElement | null)?.focus();
				}
			}}
			placeholder="Name or note"
			type="search"
			enterkeyhint="search"
		/>
	</label>
	<button class="toggle" class:on={active > 0} aria-expanded={panelOpen} onclick={() => (panelOpen = !panelOpen)}>
		<svg class="fi" viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6h16M7 12h10M10 18h4" /></svg> Filter{#if active > 0}<span class="count">{active}</span>{/if}
		<span class="dim2"><Icon name={panelOpen ? 'up' : 'down'} size={14} /></span>
	</button>
</div>

{#if store.filterChips.length > 0}
	<div class="chips">
		{#each store.filterChips as c (c.id)}
<span class="chip-wrap" animate:flip={{ duration: 240, easing: quintOut }} in:popIn={{ duration: 260 }} out:popIn={{ duration: 140 }}><Chip active onclick={() => store.removeChip(c.id)} oncontextmenu={(e) => { e.preventDefault(); store.removeChip(c.id); }} title="Remove this filter">
				{chipText(c)} <Icon name="close" size={12} />
			</Chip></span>
		{/each}
		{#if showCount}<span class="cap dim1 count-line">{store.filtered.length} of {store.transactions.length} rows</span>{/if}
		<button class="link cap clear" onclick={() => store.resetFilters()}>Clear all</button>
	</div>
{/if}

{#if panelOpen}
	<div class="fwrap" class:phone={!store.wide} use:portal={!store.wide}>
	<button class="scrim" aria-label="Close filters" onclick={() => (panelOpen = false)}></button>
	<div class="panel" role={store.wide ? 'group' : 'dialog'} aria-modal={store.wide ? undefined : true} aria-label="Filters" tabindex="-1" use:modal={{ onclose: () => (panelOpen = false), back: false, on: !store.wide }}>
		<div class="sheet-head">
			<b>Filters</b>{#if active}<span class="cnt">{active}</span>{/if}
			<span class="sp"></span>
			{#if active}<button class="reset" onclick={() => store.resetFilters()}>Reset</button>{/if}
			<button class="done top" onclick={() => (panelOpen = false)}>Done</button>
		</div>
		<div class="tabs" role="tablist" aria-label="Filter groups">
			{#each TABS as t (t.id)}
				<button role="tab" class="tab" class:on={tab === t.id} class:set={tabSet(t.id)} aria-selected={tab === t.id} onclick={() => (tab = t.id)}>{t.name}{#if tabSet(t.id)}<i aria-hidden="true"></i>{/if}</button>
			{/each}
		</div>
		{#if tab === 'date'}
		<div class="group">
			<span class="label">Date</span>
			<div class="wrap">
				<span class="stepper" onwheel={(e) => { e.preventDefault(); stepMonth(e.deltaY < 0 ? 1 : -1); }}>
					<button aria-label="Previous month" onclick={() => stepMonth(-1)}><Icon name="left" size={16} /></button>
					<span class="cap month">{monthLabel}</span>
					<button aria-label="Next month" onclick={() => stepMonth(1)}><Icon name="right" size={16} /></button>
				</span>
				<Chip active={!store.filter.month && !store.filter.from && !store.filter.to} onclick={() => store.setFilterPart('month', '')}>All time</Chip>
				<Chip active={store.filter.month === thisMonth} onclick={() => store.setFilterPart('month', store.filter.month === thisMonth ? '' : thisMonth)}>This month</Chip>
				<Chip active={store.filter.month === '30d'} onclick={() => store.setFilterPart('month', store.filter.month === '30d' ? '' : '30d')}>30 days</Chip>
				<Chip active={!store.filter.month && store.filter.from === periodRange(fyOf(store.today))[0] && store.filter.to === periodRange(fyOf(store.today))[1]} onclick={() => store.showFy(fyOf(store.today))}>This FY</Chip>
				<Chip active={!store.filter.month && store.filter.from === periodRange(lastFy)[0] && store.filter.to === periodRange(lastFy)[1]} onclick={() => store.showFy(lastFy)}>Last FY</Chip>
				<Chip active={periodOpen || isCustom} onclick={() => (periodOpen = !periodOpen)}>{isCustom ? periodText : 'Period…'}</Chip>
			</div>
			{#if periodOpen || isCustom}
				<div class="period">
					<RangeCalendar from={store.filter.from || ''} to={store.filter.to || ''} today={store.today} onchange={(f, t) => { store.setFilterPart('month', ''); store.setPeriod(f, t); }} ondone={() => (periodOpen = false)} />
				</div>
			{/if}
		</div>
		{/if}
		{#if tab === 'kind'}<div class="group"><KindFilter /></div>{/if}
		{#if tab === 'show'}
		<div class="group">
			<span class="label">Show</span>
			<ShowFilters />
		</div>
		{/if}
		{#if tab === 'accounts'}
		<div class="group">
			<span class="label">Accounts</span>
			<AccountStrip />
		</div>
		{/if}
		{#if tab === 'amount'}
		<div class="group">
			<AmountFilter />
		</div>
		{/if}
		{#if tab === 'category'}
		<div class="group">
			<CategoryList />
		</div>
		{/if}
		<div class="foot">
			<button class="results" onclick={() => (panelOpen = false)}>Show {store.rows.length} {store.rows.length === 1 ? 'payment' : 'payments'}</button>
		</div>
	</div>
	</div>
{/if}

<style>
	.period { display: flex; flex-wrap: wrap; gap: 8px; align-items: end; margin-top: 8px; width: 100%; }
	.bar {
		display: flex;
		gap: calc(6 * var(--dp));
		align-items: center;
	}
	.search {
		flex: 1;
		position: relative;
		display: flex;
		align-items: center;
	}
	.glyph {
		position: absolute;
		left: calc(10 * var(--dp));
		width: calc(12 * var(--dp));
		height: calc(12 * var(--dp));
		fill: none;
		stroke: var(--dim-2);
		stroke-width: 2;
		stroke-linecap: round;
		pointer-events: none;
	}
	input[type='search'] {
		width: 100%;
		height: calc(28 * var(--dp));
		padding: 0 calc(10 * var(--dp)) 0 calc(28 * var(--dp));
		border-radius: calc(8 * var(--dp));
		background: var(--chip);
		border: 1px solid transparent;
		transition: background-color 100ms var(--ease), border-color 100ms var(--ease);
	}
	input::placeholder {
		color: var(--dim-4);
	}
	input[type='search']:focus {
		background: rgb(var(--fg-rgb) / 0.12);
		border-color: var(--accent);
		outline: none; /* one ring, not two */
		box-shadow: 0 0 0 1px var(--accent);
	}
	input[type='search']::-webkit-search-cancel-button {
		display: none;
	}
	.toggle {
		height: calc(28 * var(--dp));
		padding: 0 calc(10 * var(--dp));
		border-radius: calc(8 * var(--dp));
		background: var(--chip);
		font-size: var(--fs-caption);
		display: inline-flex;
		align-items: center;
		gap: calc(5 * var(--dp));
		white-space: nowrap;
	}
	@media (pointer: coarse) {
		input[type='search'],
		.toggle {
			height: 44px;
		}
	}
	.fi {
		width: 16px;
		height: 16px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
	}
	@media (hover: hover) { .toggle:hover {
		background: var(--chip-hover);
	} }
	.toggle.on {
		background: var(--chip-active);
		color: var(--accent-text);
		font-weight: 700;
	}
	.count {
		min-width: calc(14 * var(--dp));
		height: calc(14 * var(--dp));
		border-radius: var(--r-pill);
		background: var(--accent);
		color: var(--bg);
		display: inline-grid;
		place-items: center;
		font-size: calc(9 * var(--dp));
		font-weight: 700;
		padding: 0 3px;
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: calc(5 * var(--dp));
		align-items: center;
	}
	.count-line {
		margin-left: auto;
	}
	.chips .clear {
		margin-left: auto;
	}
	.count-line + .clear {
		margin-left: 0;
	}
	.link {
		color: var(--accent);
		font-weight: 700;
	}
	.panel {
		display: grid;
		gap: calc(10 * var(--dp));
		padding: calc(10 * var(--dp)) var(--row-px);
		border-radius: var(--radius);
		background: var(--fill-normal);
		animation: open var(--t-mid) var(--ease-settle);
	}
	.group {
		display: grid;
		gap: calc(5 * var(--dp));
		min-width: 0;
	}
	.group > :global(*) {
		min-width: 0;
	}
	.label {
		font-size: var(--fs-caption);
		font-weight: 700;
		color: var(--dim-2);
	}
	.wrap {
		display: flex;
		flex-wrap: wrap;
		gap: calc(5 * var(--dp));
		align-items: center;
	}
	.stepper {
		display: inline-flex;
		align-items: center;
		height: calc(26 * var(--dp));
		border-radius: var(--r-pill);
		background: var(--chip);
	}
	.stepper button {
		display: inline-grid;
		place-items: center;
		width: calc(24 * var(--dp));
		height: 100%;
		border-radius: var(--r-pill);
	}
	@media (pointer: coarse) {
		.stepper button { position: relative; }
		.stepper button::after { content: ''; position: absolute; inset: -5px -7px; }
	}
	@media (hover: hover) { .stepper button:hover {
		background: var(--chip-hover);
	} }
	.month {
		min-width: calc(80 * var(--dp));
		text-align: center;
	}
	.tabs {
		display: flex;
		gap: 2px;
		overflow-x: auto;
		scrollbar-width: none;
		border-bottom: 1px solid var(--sep);
	}
	.tabs::-webkit-scrollbar {
		display: none;
	}
	.tab {
		position: relative;
		flex: none;
		min-height: 40px;
		padding: 0 12px;
		font-size: 14px;
		font-weight: 600;
		color: var(--dim-1);
	}
	@media (max-width: 379px) { .tabs { justify-content: space-between; gap: 0; } .tab { padding: 0 5px; font-size: 13px; } }
	.tab.on {
		color: var(--accent-text);
		box-shadow: inset 0 -2px 0 var(--accent);
	}
	.tab i {
		display: inline-block;
		width: 6px;
		height: 6px;
		margin-left: 5px;
		border-radius: 50%;
		background: var(--accent);
		vertical-align: middle;
	}
	.foot {
		position: sticky;
		bottom: 0;
		display: flex;
		padding-top: 8px;
		background: var(--bg);
	}
	.results {
		flex: 1;
		min-height: 44px;
		border-radius: var(--r-lg);
		background: var(--accent);
		color: var(--bg);
		font-weight: 700;
		font-size: 14px;
	}
	.done {
		color: var(--accent);
		font-weight: 700;
		min-height: 32px;
		padding: 0 calc(8 * var(--dp));
		border-radius: var(--radius);
	}
	@media (hover: hover) { .done:hover {
		background: rgb(var(--accent-rgb) / 0.1);
	} }
	.scrim {
		display: none;
	}
	.sheet-head { display: none; }
	/* Phone (the app's phone layout, under 900 px): a bottom sheet in <body>, above the tab bar. */
	.phone .scrim {
		display: block;
		position: fixed;
		inset: 0;
		z-index: var(--z-sheet);
		background: var(--scrim);
		animation: fade 180ms var(--ease);
	}
	.phone .done {
		min-height: 44px;
	}
	@keyframes fade {
		from {
			opacity: 0;
		}
	}
	/* Follow through: a 1% overshoot, then it settles. */
	@keyframes open {
		0% {
			opacity: 0;
			transform: scale(0.97);
		}
		70% {
			opacity: 1;
			transform: scale(1.01);
		}
	}
	.phone .panel {
		position: fixed;
		left: 0;
		right: 0;
		bottom: var(--tabbar-h, 72px);
		z-index: calc(var(--z-sheet) + 1);
		max-height: calc(100dvh - var(--tabbar-h, 72px) - 56px);
		overflow: auto;
		overscroll-behavior: contain;
		border-radius: 18px 18px 0 0;
		background: var(--bg);
		border-top: 1px solid var(--border-normal);
		padding: 0 16px 16px;
		box-shadow: 0 -12px 40px rgb(0 0 0 / 0.45);
		animation: sheet 220ms var(--ease);
	}
	.phone .sheet-head {
		display: flex;
		align-items: center;
		gap: 8px;
		position: sticky;
		top: 0;
		z-index: 1;
		margin: 0 -16px;
		padding: 12px 16px 10px;
		background: var(--bg);
		border-bottom: 1px solid var(--sep);
	}
	.sheet-head b { font-size: 15px; }
	.sheet-head .cnt { min-width: 20px; height: 20px; padding: 0 6px; border-radius: var(--r-md); background: var(--accent-container); color: var(--accent-text); font-size: 12px; font-weight: 700; display: inline-grid; place-items: center; }
	.sheet-head .sp { flex: 1; }
	.sheet-head .reset { min-height: 40px; padding: 0 12px; border: 0; border-radius: var(--r-md); background: var(--chip); color: var(--fg); font: inherit; font-size: 13px; font-weight: 600; }
	.phone .done.top { min-height: 40px; padding: 0 16px; background: var(--accent-container); color: var(--accent-text); border-radius: var(--r-md); }
	@keyframes sheet {
		from {
			transform: translateY(40px);
			opacity: 0;
		}
	}
</style>
