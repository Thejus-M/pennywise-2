<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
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
	import FilterToolbar from '#lib/sections/FilterToolbar.svelte';
	import { onKeyboard } from '#lib/keyboard.ts';
	import MonthBar from '#lib/sections/MonthBar.svelte';
	import FilterBar from '#lib/sections/FilterBar.svelte';
	import TxnList from '#lib/sections/TxnList.svelte';
	import RowPanel from '#lib/sections/RowPanel.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import { rupees } from '#lib/format.ts';
	import { shownSums } from '#lib/insights.ts';
	import SelectBar from '#lib/sections/SelectBar.svelte';
	import AiBar from '#lib/sections/AiBar.svelte';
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
		if (got) store.useUrlFilter(got.filter, got.picks);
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
		const qs = filterToQuery(store.filter, store.picks);
		untrack(() => {
			if (qs === written) return;
			written = qs;
			if (sameQuery(qs, location.search)) return;
			replaceState(qs ? `?${qs}` : location.pathname, {});
		});
	});

	// A cold load keeps every account key from the URL (none are known
	// yet). Once they are, an unknown key is dropped (QA R2-16).
	$effect(() => {
		const known = store.accountOptions.map((o: any) => o.key);
		if (known.length === 0) return;
		const stale = store.filter.accounts.filter((k: string) => !known.includes(k));
		untrack(() => stale.forEach((k: string) => store.removeChip('acct:' + k)));
	});

	let scroller = $state<HTMLElement>();
	/** The height of the month bar that stays at the top on a phone. */
	let stickH = $state(0);
	let q = $state(store.filter.q ?? '');
	let searchEl = $state<HTMLInputElement>();
	let timer: ReturnType<typeof setTimeout>;
	function onSearch() {
		clearTimeout(timer);
		timer = setTimeout(() => store.search(q), 150);
	}
	const current = $derived(store.openId ? store.transactions.find((t: any) => t.id === store.openId) : null);
	const filtered = $derived(store.filterCount > 0 || !!store.filter.q);
	let searching = $state(false);
	/** A search looks through all months: a bar that marks one month would say something else. */
	const months = $derived((store.oneMonth || !filtered) && !searching);
	/** On a phone the search has the room as soon as it is tapped. After it, the bar waits until the tap that
	 *  ended the search is over: a row must not move under the finger. */
	$effect(() => {
		const el = searchEl;
		if (!el || store.wide) return;
		let end: ReturnType<typeof setTimeout>;
		const on = () => (clearTimeout(end), (searching = true));
		const off = () => (end = setTimeout(() => (searching = false), 400));
		// The Back key of a phone closes the keyboard and leaves the focus where it is.
		const keys = onKeyboard((open) => (open && document.activeElement === el ? on() : off()));
		el.addEventListener('focus', on);
		el.addEventListener('blur', off);
		return () => (keys(), clearTimeout(end), (searching = false), el.removeEventListener('focus', on), el.removeEventListener('blur', off));
	});
	const summed = $derived(filtered || store.oneMonth);
	// Opened without a filter: one month. After the saved filter and the payments are in.
	$effect(() => {
		if (!urlReady || !store.snap || !store.transactions.length) return;
		void navTick;
		untrack(() => store.frameMonth());
	});
	const toTop = () => (scroller ? (scroller.scrollTop = 0) : window.scrollTo({ top: 0 }));
	// A transfer is one row and counts once.
	const count = $derived(store.rows.length);
	const inAll = $derived(M.collapseTransfers(store.transactions, store.snap?.transfers ?? [], store.transactions).length);
	const shown = $derived(shownSums(store.filtered, store.transactions, store.picks));
	const toolItems = $derived<MenuItem[]>([
		store.oneMonth
			? { icon: 'calendar', label: 'Show all months', run: () => { store.pickMonth(''); toTop(); } }
			: { icon: 'calendar', label: 'Show one month', run: () => { store.pickMonth(store.today.slice(0, 7)); toTop(); } },
		{ icon: 'refresh', label: store.findingTransfers ? 'Looking for transfers…' : 'Find transfers', disabled: store.findingTransfers || store.offline, run: () => void store.findTransfers() },
		{ icon: 'copy', label: 'Payments saved twice', run: () => (copiesOpen = true) },
		{ icon: 'down', label: `Save ${count} ${count === 1 ? 'payment' : 'payments'} as CSV`, disabled: !count, run: () => { store.exportCsv(); store.toast('Saved as a CSV file.', '', undefined, 'csv'); } }
	]);
	function keys(e: KeyboardEvent) {
		const typing = e.target instanceof HTMLInputElement || e.target instanceof HTMLTextAreaElement;
		if ((e.key === '/' && !typing) || (e.key === 'f' && (e.ctrlKey || e.metaKey))) {
			e.preventDefault();
			searchEl?.focus();
		} else if (store.reviewRun && !typing && !e.ctrlKey && !e.metaKey && !e.altKey && /^[rsRS]$/.test(e.key) && !e.defaultPrevented) {
			e.preventDefault();
			if (/r/i.test(e.key)) store.reviewNext(store.openId ?? undefined);
			else store.skipReview();
		} else if (e.key === 'Escape' && !typing && store.reviewRun) store.stopReview();
		else if (e.key === 'Escape' && !typing && store.openId) store.closeRow();
	}
</script>

{#snippet tools()}
	<div class="tools">
		<span class="count">{filtered ? `${count} of ${inAll}` : count} {(filtered ? inAll : count) === 1 ? 'payment' : 'payments'}</span>
		<Button kind="quiet" small title="Tick many payments and change them together (X)" pressed={store.selectionMode} onclick={() => (store.selectionMode ? store.endSelect() : (store.selectionMode = true))}>{store.selectionMode ? 'Done' : 'Select'}</Button>
		<Menu items={toolItems} label="More" />
	</div>
{/snippet}
{#snippet sums()}
	{#if summed && (shown.spent || shown.came)}
		<p class="sums">{#if shown.spent}<span>Spent <b class="num">{rupees(shown.spent)}</b></span>{/if}{#if shown.came}<span>Came in <b class="num">{rupees(shown.came)}</b></span>{/if}</p>
	{/if}
{/snippet}

<svelte:window onkeydown={keys} />
<svelte:head><title>Transactions · pennywise</title></svelte:head>

{#if store.wide}
	<div class="page fills-window" class:alone={!current} style="--detail-w: {detailW}px">
		<section class="center" aria-label="Transactions">
			<div class="top">
				<h1>Transactions</h1>
				{@render tools()}
			</div>
			{#if copiesOpen}<div class="copies card"><CopiesCard /><IconBtn icon="close" label="Close" tip="left" onclick={() => (copiesOpen = false)} /></div>{/if}
			<ReviewBar />
			<AiBar />
			{#if months}<MonthBar onpick={toTop} />{/if}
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
						if (e.key === 'Escape') { q = ''; store.search(''); }
					}}
				/>
			</label>
			<div class="midbar">
				<FilterToolbar />
				{#each store.filterChips as c (c.id)}
<span class="chip-wrap" animate:flip={{ duration: 240, easing: quintOut }} in:popIn={{ duration: 260 }} out:popIn={{ duration: 140 }}><Chip active onclick={() => store.removeChip(c.id)} title="Remove this filter">{c.label} <Icon name="close" size={12} /></Chip></span>
				{/each}
			</div>
			{@render sums()}
			<div class="scroll" bind:this={scroller}>
				{#if scroller}<TxnList rows={store.rows} {scroller} />{/if}
			</div>
			<SelectBar />
		</section>
		<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
		<div class="grip" role="separator" aria-orientation="vertical" tabindex="0" title="Drag to resize the panel (double-click resets)" aria-label="Resize the detail panel" aria-valuenow={detailW} aria-valuemin={DW.min} aria-valuemax={DW.max} onpointerdown={gripDown} onkeydown={gripKey} ondblclick={() => setW(DW.def)}></div>
		<aside class="detail" aria-label="Selected transaction">
			{#if current}
				{#key current.id}
					<RowPanel t={current} side />
				{/key}
			{:else}
				<div class="hint">
					<p>Pick a payment to see its note and its bill. Press <kbd>?</kbd> for the keys.</p>
				</div>
			{/if}
		</aside>
	</div>
{:else}
	<main class="feed">
		<PageHeader title="Transactions" back="" />
		<ReviewBar />
		<AiBar />
		{#if months}<div class="stick" bind:offsetHeight={stickH}><MonthBar onpick={toTop} /></div>{/if}
		<FilterBar bind:searchEl showCount={false} />
		{@render tools()}
		{@render sums()}
		{#if copiesOpen}<div class="copies card"><CopiesCard /><IconBtn icon="close" label="Close" tip="left" onclick={() => (copiesOpen = false)} /></div>{/if}
		<TxnList rows={store.rows} under={months ? stickH : 0} />
		<SelectBar />
	</main>
{/if}

<style>
	.page {
		display: grid;
		position: relative;
		gap: 20px;
		height: calc(100dvh - var(--notice-h, 0px) - var(--bar-h, 0px));
		grid-template-rows: minmax(0, 1fr);
		/* The same edges as every other page and the lines above it. */
		max-width: var(--page-max);
		margin: 0 auto;
		padding: 16px var(--page-pad) 0;
	}
	.midbar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
	}
	/* The saved width of the panel stays; what is drawn leaves the list its room. A name and its amount stay
	   in one look: the list is no wider than 760px, and the panel takes what is over. 88px: the side bar. */
	.page {
		--room: calc(min(100vw - 88px, var(--page-max)) - 2 * var(--page-pad) - 20px);
		--w: max(min(var(--detail-w, 400px), var(--room) - 480px), var(--room) - 760px);
		grid-template-columns: minmax(0, 1fr) var(--w);
	}
	@media (max-width: 1239px) {
		.page { --w: clamp(300px, var(--detail-w, 360px), var(--room) - 340px); }
		/* No payment open: the list has the page, and keeps its left edge when one opens. */
		.page.alone { grid-template-columns: minmax(0, 860px); }
		.page.alone .detail, .page.alone .grip { display: none; }
	}
	.detail {
		overflow: auto;
		padding-bottom: 24px;
	}
	.center {
		position: relative; /* the bar of the ticked payments stands on the list */
		display: flex;
		flex-direction: column;
		gap: 12px;
		min-width: 0;
		min-height: 0;
	}
	.top {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 12px;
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
		container: payments / inline-size;
	}
	.grip {
		position: absolute;
		z-index: 20;
		top: 16px;
		bottom: 0;
		right: calc(var(--page-pad) + var(--w) + 3px);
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
	.grip:focus-visible::after, .grip:active::after {
		opacity: 0.7;
	}
	@media (hover: hover) { .grip:hover::after {
		opacity: 0.7;
	} }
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
	.detail :global(.panel.side),
	.hint {
		min-height: 100%;
		box-sizing: border-box;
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
	.stick { position: sticky; top: 0; z-index: var(--z-sticky); margin: -4px calc(var(--page-pad) * -1) 0; padding: 4px var(--page-pad); background: var(--bg); }
	.tools { display: flex; align-items: center; gap: 4px; }
	.tools .count { margin-right: auto; padding: 0 8px 0 4px; white-space: nowrap; }
	.sums { display: flex; flex-wrap: wrap; gap: 2px 18px; margin: 0 4px; color: var(--dim-1); font-size: 13px; }
	/* Phone: the count and the sums are one group, close to the list. */
	.feed .sums { margin-top: -14px; }
	.copies { position: relative; padding-right: 52px; }
	.copies > :global(:last-child) { position: absolute; top: 8px; right: 8px; }
	.feed {
		padding: 8px var(--page-pad) 48px;
		display: grid;
		/* Never wider than the screen: a long month bar scrolls inside itself. */
		grid-template-columns: minmax(0, 1fr);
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
