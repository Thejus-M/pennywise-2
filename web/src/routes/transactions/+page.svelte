<script lang="ts">
	import CheckDraw from '#lib/ui/CheckDraw.svelte';
	import CopiesCard from '#lib/shell/CopiesCard.svelte';
	let copiesOpen = $state(false);
	// The detail pane width: drag the grip on its left edge (keys: arrows, Home resets).
	const DW = { min: 300, max: 760, def: 400 };
	const clampW = (v: number) => Math.round(Math.min(DW.max, Math.max(DW.min, v)));
	let detailW = $state(
		typeof localStorage !== 'undefined' ? clampW(Number(localStorage.getItem('pw.detailW')) || DW.def) : DW.def
	);
	function setW(v: number) {
		detailW = clampW(v);
		try { localStorage.setItem('pw.detailW', String(detailW)); } catch {}
	}
	function gripDown(e: PointerEvent) {
		const el = e.currentTarget as HTMLElement;
		el.setPointerCapture(e.pointerId);
		const x0 = e.clientX, w0 = detailW;
		const move = (m: PointerEvent) => setW(w0 + (x0 - m.clientX));
		const up = () => { el.removeEventListener('pointermove', move); el.removeEventListener('pointerup', up); el.removeEventListener('pointercancel', up); };
		el.addEventListener('pointermove', move);
		el.addEventListener('pointerup', up);
		el.addEventListener('pointercancel', up);
	}
	function gripKey(e: KeyboardEvent) {
		const step = e.shiftKey ? 48 : 16;
		if (e.key === 'ArrowLeft') setW(detailW + step);
		else if (e.key === 'ArrowRight') setW(detailW - step);
		else if (e.key === 'Home') setW(DW.def);
		else return;
		e.preventDefault();
	}
	import { popIn, quintOut } from '#lib/motion.ts';
	import { flip } from 'svelte/animate';
	// Transactions: filters | search + list | details. The list scrolls in
	// its own pane; ↑ ↓ move and open rows, / searches.
	import { store, M } from '#lib/store.svelte.ts';
	import FiltersPane from '#lib/sections/FiltersPane.svelte';
	import FilterBar from '#lib/sections/FilterBar.svelte';
	import TxnList from '#lib/sections/TxnList.svelte';
	import RowPanel from '#lib/sections/RowPanel.svelte';
	import Header from '#lib/sections/Header.svelte';
	import ReviewBar from '#lib/sections/ReviewBar.svelte';
	import Chip from '#lib/ui/Chip.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { onMount, tick, untrack } from 'svelte';
	import { page } from '$app/state';
	import { afterNavigate, replaceState } from '$app/navigation';
	import { filterToQuery, queryToFilter, sameQuery } from '#lib/urlFilter.ts';

	// TR11: the filter lives in the query string too. A link opens with its
	// filter; every change rewrites the URL in place (no history entry).
	// Read on mount and again after every navigation, so a new query on this
	// same route (a drill-down link, back/forward) is read too. Reading
	// twice for the same URL is harmless.
	let urlReady = $state(false);
	let navTick = $state(0);
	// The query this page last wrote or checked. A plain variable, so the
	// effect below writes at most once per filter change (QA R1-1).
	let written: string | null = null;
	function readUrl(url: URL) {
		const got = queryToFilter(new URLSearchParams(url.search), M.defaultFilter(), store.accountOptions.map((o: any) => o.key));
		if (got) store.useUrlFilter(got.filter, got.category, got.subcategory);
		q = store.filter.q ?? '';
		written = null;
		navTick++;
		urlReady = true;
	}
	onMount(() => readUrl(new URL(location.href)));
	afterNavigate((nav) => {
		if (nav.to?.url) readUrl(nav.to.url);
	});
	$effect(() => {
		if (!urlReady) return;
		void navTick;
		const qs = filterToQuery(store.filter, store.category, store.subcategory);
		untrack(() => {
			if (qs === written) return;
			written = qs;
			if (sameQuery(qs, location.search)) return;
			replaceState(qs ? `?${qs}` : location.pathname, {});
		});
	});

	// QA R2-1: from 900 to 1240 px the filters pane is hidden. A Filters
	// button opens it over the list, and the active filters show as chips.
	let paneOpen = $state(false);
	let paneBtn = $state<HTMLButtonElement>();
	let paneEl = $state<HTMLDivElement>();
	/** Opens the pane and moves focus into it (QA R3-8). */
	async function togglePane() {
		if (paneOpen) return closePane();
		paneOpen = true;
		await tick();
		paneEl?.querySelector<HTMLElement>('button, a[href], input, select, [tabindex]:not([tabindex="-1"])')?.focus();
	}
	function closePane() {
		paneOpen = false;
		paneBtn?.focus();
	}

	// A cold load keeps every account key from the URL (none are known
	// yet). Once they are, an unknown key is dropped (QA R2-16).
	$effect(() => {
		const known = store.accountOptions.map((o: any) => o.key);
		if (known.length === 0) return;
		const stale = store.filter.accounts.filter((k: string) => !known.includes(k));
		untrack(() => stale.forEach((k: string) => store.removeChip('acct:' + k)));
	});

	let scroller = $state<HTMLElement>();
	// Export CSV acknowledges with a tick for a moment.
	let exported = $state(false);
	let exportTimer: ReturnType<typeof setTimeout> | undefined;
	function exportNow() {
		store.exportCsv();
		exported = true;
		clearTimeout(exportTimer);
		exportTimer = setTimeout(() => (exported = false), 1600);
	}
	let q = $state(store.filter.q ?? '');
	let searchEl = $state<HTMLInputElement>();
	let timer: ReturnType<typeof setTimeout>;
	function onSearch() {
		clearTimeout(timer);
		timer = setTimeout(() => store.setFilterPart('q', q), 150);
	}
	const current = $derived(store.openId ? store.transactions.find((t: any) => t.id === store.openId) : null);
	const total = $derived(
		store.filtered.reduce((s: number, t: any) => (t.transferId || t.transferSelf ? s : s + t.amount), 0)
	);
	function keys(e: KeyboardEvent) {
		const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
		if ((e.key === '/' && !typing) || (e.key === 'f' && (e.ctrlKey || e.metaKey))) {
			e.preventDefault();
			searchEl?.focus();
		} else if (e.key === 'Escape' && paneOpen) closePane();
		else if (e.key === 'Escape' && !typing && store.reviewRun) store.stopReview();
		else if (e.key === 'Escape' && !typing && store.openId) store.closeRow();
	}
</script>

<svelte:window onkeydown={keys} />
<svelte:head><title>Transactions · pennywise</title></svelte:head>

{#if store.wide}
	<div class="page" style="--detail-w: {detailW}px">
		{#if paneOpen}<button class="pane-scrim" aria-label="Close filters" onclick={closePane}></button>{/if}
		<div class="filters" class:open={paneOpen} bind:this={paneEl}><FiltersPane /></div>
		<section class="center" aria-label="Transactions">
			<div class="top">
				<h1>Transactions</h1>
				<span class="count">{store.filtered.length} of {store.transactions.length} · net <span class="num" class:debit={total < 0} class:credit={total > 0}>{total < 0 ? '-' : '+'}₹{M.formatGrouped(Math.abs(total))}</span>
					<button class="btn small ghost" title="Find moves between your own accounts (undo works)" disabled={store.findingTransfers} onclick={() => store.findTransfers()}>{store.findingTransfers ? 'Looking…' : 'Find transfers'}</button>
					<button class="btn small ghost" title="Payments saved twice in two wordings: keep one of each (undo works)" onclick={() => { copiesOpen = !copiesOpen; if (copiesOpen) store.fixCopies(); }}>Fix copies</button>
					<button class="btn small ghost" title="Download the rows shown as CSV" onclick={exportNow}>{#key exported}<span in:popIn={{ duration: 260 }}>{#if exported}Exported <CheckDraw />{:else}Export CSV{/if}</span>{/key}</button></span>
			</div>
			{#if copiesOpen}<div class="copies card"><CopiesCard /></div>{/if}
			<ReviewBar />
			<label class="search">
				<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4.5 4.5" /></svg>
				<input
					bind:this={searchEl}
					bind:value={q}
					oninput={onSearch}
					type="search"
					placeholder="Search name, note, amount or category"
					onkeydown={(e) => {
						if (e.key === 'Enter') (document.querySelector('[data-row]') as HTMLElement | null)?.focus();
						if (e.key === 'Escape') { q = ''; store.setFilterPart('q', ''); }
					}}
				/>
			</label>
			<div class="midbar">
				<button class="btn small" class:on={store.filterCount > 0} bind:this={paneBtn} aria-expanded={paneOpen} onclick={togglePane}>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 6h16M7 12h10M10 18h4" /></svg>
					Filters{#if store.filterCount > 0}<span class="badge">{store.filterCount}</span>{/if}
				</button>
				{#each store.filterChips as c (c.id)}
<span class="chip-wrap" animate:flip={{ duration: 240, easing: quintOut }} in:popIn={{ duration: 260 }} out:popIn={{ duration: 140 }}><Chip active onclick={() => store.removeChip(c.id)} title="Remove this filter">{c.label} <Icon name="close" size={12} /></Chip></span>
				{/each}
				{#if store.filterChips.length > 0}<button class="link" onclick={() => store.clearFilters()}>Clear all</button>{/if}
			</div>
			<div class="scroll" class:staged={!!current} bind:this={scroller}>
				{#if scroller}<TxnList rows={store.rows} {scroller} />{/if}
			</div>
		</section>
		<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
		<div class="grip" role="separator" aria-orientation="vertical" tabindex="0" title="Drag to resize the panel (double-click resets)" aria-label="Resize the detail panel" aria-valuenow={detailW} aria-valuemin={DW.min} aria-valuemax={DW.max} onpointerdown={gripDown} onkeydown={gripKey} ondblclick={() => setW(DW.def)}></div>
		<aside class="detail" aria-label="Selected transaction">
			{#if current}
				{#key current.id + (store.editId ?? '')}
					<RowPanel t={current} side />
				{/key}
			{:else}
				<div class="hint">
					<p>Pick a transaction to see where it came from, or to change its name, category or note.</p>
					<dl>
						<dt>/</dt><dd>search</dd>
						<dt>↑ ↓</dt><dd>move between rows</dd>
						<dt>F2</dt><dd>edit</dd>
						<dt>I</dt><dd>explain</dd>
						{#if !store.cashewTracks}<dt>R</dt><dd>mark reviewed</dd>{/if}
						<dt>Esc</dt><dd>close</dd>
						<dt>?</dt><dd>every key</dd>
					</dl>
				</div>
			{/if}
		</aside>
	</div>
{:else}
	<main class="feed">
		<Header back />
		<h1 class="ptitle">Transactions</h1>
		<ReviewBar />
		<FilterBar bind:searchEl showCount={false} />
		<p class="phone-count">{store.filtered.length} of {store.transactions.length} rows <button class="link" disabled={store.findingTransfers} onclick={() => store.findTransfers()}>{store.findingTransfers ? 'Looking…' : 'Find transfers'}</button> <button class="link" onclick={exportNow}>{#key exported}<span in:popIn={{ duration: 260 }}>{#if exported}Exported <CheckDraw />{:else}Export CSV{/if}</span>{/key}</button></p>
		<TxnList rows={store.rows} />
	</main>
{/if}

<style>
	.page {
		display: grid;
		grid-template-columns: 260px minmax(320px, 1fr) var(--detail-w, 400px);
		position: relative;
		gap: 20px;
		height: 100dvh;
		grid-template-rows: minmax(0, 1fr);
		max-width: var(--page-max);
		margin: 0 auto;
		padding: 16px 28px 0;
	}
	.midbar,
	.pane-scrim {
		display: none;
	}
	@media (max-width: 1240px) {
		.page {
			position: relative;
			grid-template-columns: minmax(280px, 1fr) min(var(--detail-w, 360px), 62vw);
		}
		.filters {
			display: none;
		}
		.filters.open {
			display: block;
			position: absolute;
			z-index: 31;
			top: 16px;
			bottom: 16px;
			left: 28px;
			width: 300px;
			padding: 16px 12px;
			border-radius: var(--radius-card);
			background: var(--bg);
			border: 1px solid var(--border-normal);
			box-shadow: 0 12px 40px rgb(0 0 0 / 0.35);
		}
		.pane-scrim {
			display: block;
			position: absolute;
			z-index: 30;
			inset: 0;
			background: var(--scrim);
		}
		.midbar {
			display: flex;
			flex-wrap: wrap;
			align-items: center;
			gap: 6px;
		}
		.midbar .btn svg {
			width: 16px;
			height: 16px;
			fill: none;
			stroke: currentColor;
			stroke-width: 2;
			stroke-linecap: round;
		}
		.midbar .btn.on {
			color: var(--accent-text);
			font-weight: 700;
		}
		.midbar .badge {
			min-width: 16px;
			height: 16px;
			margin-left: 4px;
			padding: 0 4px;
			border-radius: var(--r-pill);
			background: var(--accent);
			color: var(--bg);
			display: inline-grid;
			place-items: center;
			font-size: 10px;
			font-weight: 700;
		}
		.midbar .link {
			margin-left: auto;
			min-height: 32px;
			color: var(--accent-text);
			font-weight: 600;
			font-size: 13px;
		}
	}
	.filters,
	.detail {
		overflow: auto;
		padding-bottom: 24px;
	}
	.center {
		display: flex;
		flex-direction: column;
		gap: 12px;
		min-width: 0;
		min-height: 0;
	}
	.top {
		display: flex;
		align-items: baseline;
		justify-content: space-between;
		gap: 12px;
		padding-top: 6px;
	}
	h1 {
		margin: 0;
		font-size: var(--t-xl);
	}
	.count {
		font-size: 13px;
		color: var(--dim-2);
	}
	.search {
		position: relative;
		display: flex;
		align-items: center;
	}
	.search svg {
		position: absolute;
		left: 14px;
		width: 18px;
		height: 18px;
		fill: none;
		stroke: var(--dim-2);
		stroke-width: 2;
		stroke-linecap: round;
	}
	.search input {
		width: 100%;
		height: 46px;
		padding: 0 16px 0 42px;
		border-radius: 23px;
		background: var(--surface);
		border: 1px solid transparent;
		font-size: 15px;
	}
	.search input:focus {
		border-color: var(--accent);
	}
	.search input::placeholder {
		color: var(--dim-4);
	}
	.scroll {
		flex: 1;
		min-height: 0;
		overflow: auto;
		padding: 0 4px 24px;
		border-radius: var(--radius-card) var(--radius-card) 0 0;
		background: var(--surface);
	}
	.grip {
		position: absolute;
		z-index: 20;
		top: 16px;
		bottom: 0;
		right: calc(28px + var(--detail-w, 400px) + 6px);
		width: 14px;
		cursor: col-resize;
		touch-action: none;
		border-radius: 7px;
	}
	.grip::after {
		content: '';
		position: absolute;
		inset: 40% 5px;
		border-radius: 2px;
		background: var(--dim-3, #888);
		opacity: 0;
		transition: opacity var(--t-fast) linear;
	}
	.grip:hover::after,
	.grip:focus-visible::after,
	.grip:active::after {
		opacity: 0.7;
	}
	@media (max-width: 899px) {
		.grip {
			display: none;
		}
	}
	.detail {
		min-width: 0;
		padding: 12px 4px 24px;
		/* A tall panel scrolls inside itself: the page never scrolls, so the
		   list keeps its full height (the list looked cut off after an edit). */
		min-height: 0;
		overflow: auto;
		overscroll-behavior: contain;
	}
	/* Staging: with a row open, the others step back a little. */
	.scroll.staged :global([data-row]:not(.current)) {
		opacity: 0.72;
		transition: opacity var(--t-mid) var(--ease-out);
	}
	.scroll.staged :global([data-row]:hover) {
		opacity: 1;
	}
	.detail :global(.panel.side),
	.hint {
		min-height: calc(100dvh - 40px);
	}
	.detail :global(.panel.side) {
		background: var(--surface);
		border-radius: var(--radius-card);
		padding: 20px !important;
		align-content: start;
	}
	.hint {
		padding: 20px;
		border-radius: var(--radius-card);
		background: var(--surface);
		color: var(--dim-2);
		font-size: 14px;
	}
	.hint p {
		margin: 0 0 14px;
	}
	.hint dl {
		margin: 0;
		display: grid;
		grid-template-columns: auto 1fr;
		gap: 6px 14px;
	}
	.hint dt {
		font-family: var(--mono);
		font-weight: 700;
		color: var(--fg);
	}
	.hint dd {
		margin: 0;
	}
	.count .btn {
		margin-left: 8px;
	}
	.ptitle {
		margin: 0 4px;
		font-size: var(--t-xl);
	}
	.phone-count {
		display: flex;
		justify-content: space-between;
		align-items: center;
		margin: 0 4px;
		font-size: 13px;
		color: var(--dim-2);
	}
	.phone-count .link {
		min-height: 40px;
		color: var(--accent-text);
		font-weight: 600;
	}
	.feed {
		width: min(100%, 560px);
		margin: 0 auto;
		padding: 12px 12px 48px;
		display: grid;
		gap: 12px;
	}
	.copies {
		margin: 8px 0;
		padding: 12px 14px;
	}
	/* Phone: the search is one round button that grows into the field when tapped. */
	@media (max-width: 899px) {
		.search { width: 46px; transition: width var(--t-xslow) var(--ease-spring); }
		.search:focus-within, .search:has(input:not(:placeholder-shown)) { width: 100%; }
		.search input { padding-left: 46px; padding-right: 0; cursor: pointer; }
		.search:focus-within input, .search:has(input:not(:placeholder-shown)) input { padding-right: 16px; cursor: text; }
		.search svg { left: 14px; pointer-events: none; }
		.search input::placeholder { opacity: 0; }
		.search:focus-within input::placeholder { opacity: 1; transition: opacity var(--t-slow) 120ms; }
	}
	@media (max-width: 899px) and (prefers-reduced-motion: reduce) { .search { transition: none; } }
</style>
