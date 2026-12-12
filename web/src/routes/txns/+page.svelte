<script lang="ts">
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, message } from '#lib/api.ts';
	import CategorySelect from '#lib/CategorySelect.svelte';
	import { addMonths, monthLabel, thisMonth } from '#lib/dates.ts';
	import { ledger, type TxnRow } from '#lib/ledger.svelte.ts';
	import { app } from '#lib/session.svelte.ts';
	import TxnList from '#lib/TxnList.svelte';
	import { buzz } from '#lib/haptics.ts';
	import { run } from '#lib/ledger.svelte.ts';
	import { today, daysAgo } from '#lib/dates.ts';
	import CategoryPicker from '#lib/CategoryPicker.svelte';
	import Sheet from '#lib/Sheet.svelte';
	import { download, toCsv } from '#lib/csv.ts';

	// Filters live in the URL, so a filtered list can be bookmarked or shared with yourself.
	const params = $derived(page.url.searchParams);
	const month = $derived(params.get('month') ?? '');
	const account = $derived(params.get('account') ?? '');
	const categoryId = $derived(params.get('category') ?? '');
	const review = $derived(params.get('review') === '1');
	const transfer = $derived(params.get('transfer') === 'suggested');
	const refund = $derived(params.get('refund') === 'open');
	const dup = $derived(params.get('dup') === '1');
	const from = $derived(params.get('from') ?? '');
	const to = $derived(params.get('to') ?? '');
	const min = $derived(params.get('min') ?? '');
	const max = $derived(params.get('max') ?? '');
	const dir = $derived(params.get('dir') ?? '');
	const extra = $derived([from, to, min, max, dir].filter(Boolean).length);
	let showMore = $state(false);
	let minIn = $state(page.url.searchParams.get('min') ?? '');
	let maxIn = $state(page.url.searchParams.get('max') ?? '');

	// Saved filters live on this device only (they hold no money data, only a search).
	type Saved = { name: string; search: string };
	const SAVED_KEY = 'pw-saved-filters';
	let saved = $state<Saved[]>(JSON.parse(globalThis.localStorage?.getItem(SAVED_KEY) ?? '[]'));
	const persist = () => localStorage.setItem(SAVED_KEY, JSON.stringify(saved));
	const current = $derived.by(() => {
		const p = new URLSearchParams(page.url.search);
		p.sort();
		return p.toString();
	});
	function saveFilter() {
		const name = prompt_name();
		if (!name) return;
		saved = [...saved.filter((s) => s.name !== name), { name, search: current }];
		persist();
		buzz('select');
	}
	// A name from what the filter does (no browser dialog).
	function prompt_name(): string {
		const bits = [
			params.get('q') && `“${params.get('q')}”`,
			month && monthLabel(month),
			dir === 'in' ? 'Money in' : dir === 'out' ? 'Money out' : '',
			min && `≥ ₹${min}`,
			max && `≤ ₹${max}`,
			from && `from ${from}`,
			to && `to ${to}`,
			review && 'Needs review'
		].filter(Boolean);
		return bits.join(' · ').slice(0, 40) || 'All payments';
	}
	function useSaved(s: Saved) {
		buzz('tap');
		goto(`/txns${s.search ? '?' + s.search : ''}`, { replace: true });
	}
	function dropSaved(s: Saved) {
		saved = saved.filter((x) => x !== s);
		persist();
	}
	function period(kind: '30' | 'month' | 'fy') {
		buzz('tap');
		const u = new URL(page.url.href);
		for (const k of ['month', 'from', 'to']) u.searchParams.delete(k);
		if (kind === '30') u.searchParams.set('from', daysAgo(30));
		else if (kind === 'month') u.searchParams.set('month', thisMonth());
		else {
			const t = today();
			const y = Number(t.slice(0, 4));
			const startY = Number(t.slice(5, 7)) >= fyStart ? y : y - 1;
			u.searchParams.set('from', `${startY}-${String(fyStart).padStart(2, '0')}-01`);
		}
		goto(u.pathname + u.search, { replace: true });
	}
	let fyStart = $state(4);
	$effect(() => {
		if (!app.locked)
			api('/views/settings')
				.then((r) => (fyStart = Number(r.settings.fy_start_month ?? 4)))
				.catch(() => {});
	});

	// Selection mode (long press a row).
	let selected = $state<Set<string> | null>(null);
	let picking = $state(false);
	let busy = $state(false);
	function toggle(id: string) {
		const s = new Set(selected ?? []);
		if (s.has(id)) s.delete(id);
		else s.add(id);
		buzz('tap');
		selected = s.size ? s : null;
	}
	function selectAll() {
		buzz('tap');
		selected = new Set(rows.map((r) => r.id));
	}
	async function bulk(name: string, args: Record<string, unknown>, done: string) {
		if (!selected) return;
		busy = true;
		try {
			await run(name, { ids: [...selected], ...args }, done);
			buzz('select');
			selected = null;
			picking = false;
		} catch (e) {
			buzz('warn');
			error = message(e);
		} finally {
			busy = false;
		}
	}
	let q = $state(page.url.searchParams.get('q') ?? '');

	let rows = $state<TxnRow[]>([]);
	let more = $state(false);
	// Big screens: the filters stand in a column on the left, always open (Pennywise 1).
	let wide = $state(false);
	$effect(() => {
		const m = matchMedia('(min-width: 1240px)');
		wide = m.matches;
		const on = () => (wide = m.matches);
		m.addEventListener('change', on);
		return () => m.removeEventListener('change', on);
	});
	let error = $state('');
	let loading = $state(false);
	const PAGE = 100;

	function set(key: string, value: string) {
		if (key !== 'q') buzz('tap');
		const u = new URL(page.url.href);
		if (value) u.searchParams.set(key, value);
		else u.searchParams.delete(key);
		goto(u.pathname + u.search, { replace: true, reset: false });
	}

	function query(before?: TxnRow): string {
		const p = new URLSearchParams();
		if (month) p.set('month', month);
		if (account) p.set('account', account);
		if (categoryId) p.set('category', categoryId);
		if (review) p.set('review', '1');
		if (transfer) p.set('transfer', 'suggested');
		if (refund) p.set('refund', 'open');
		if (dup) p.set('dup', '1');
		if (params.get('q')) p.set('q', params.get('q')!);
		for (const k of ['from', 'to', 'min', 'max', 'dir']) if (params.get(k)) p.set(k, params.get(k)!);
		if (before) p.set('before', `${before.booked_on},${before.id}`);
		p.set('limit', String(PAGE));
		return p.toString();
	}

	async function load() {
		loading = true;
		try {
			const r = await api(`/views/txns?${query()}`);
			rows = r.txns;
			more = r.txns.length === PAGE;
			error = '';
		} catch (e) {
			error = message(e);
		} finally {
			loading = false;
		}
	}

	let loadingMore = false;
	async function loadMore() {
		const last = rows[rows.length - 1];
		if (!last || loadingMore) return;
		loadingMore = true;
		try {
		const r = await api(`/views/txns?${query(last)}`);
		rows = [...rows, ...r.txns];
		more = r.txns.length === PAGE;
		} finally {
			loadingMore = false;
		}
	}

	// Export every payment the filter shows (all pages), as CSV.
	let exporting = $state(false);
	async function exportCsv() {
		exporting = true;
		buzz('tap');
		try {
			const all: TxnRow[] = [];
			let before: TxnRow | undefined;
			for (let i = 0; i < 500; i++) {
				const r = await api(`/views/txns?${query(before)}`);
				all.push(...r.txns);
				if (r.txns.length < PAGE) break;
				before = r.txns[r.txns.length - 1];
			}
			download(`pennywise-payments-${today()}.csv`, toCsv(all));
			buzz('select');
		} catch (e) {
			buzz('warn');
			error = message(e);
		} finally {
			exporting = false;
		}
	}

	// Load the next page before the end of the list is reached.
	function nearEnd(node: HTMLElement) {
		const io = new IntersectionObserver((e) => e[0].isIntersecting && more && loadMore(), { rootMargin: '800px' });
		io.observe(node);
		return { destroy: () => io.disconnect() };
	}

	$effect(() => {
		void ledger.seq;
		void page.url.search;
		if (!app.locked) load();
	});

	let timer: ReturnType<typeof setTimeout>;
	function search() {
		clearTimeout(timer);
		timer = setTimeout(() => set('q', q.trim()), 250);
	}

	let searchBox: HTMLInputElement;
	function key(e: KeyboardEvent) {
		const t = e.target as HTMLElement;
		const typing = /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName) || t.isContentEditable;
		if ((e.key === '/' && !typing) || ((e.ctrlKey || e.metaKey) && e.key === 'f')) {
			e.preventDefault();
			searchBox?.focus();
			return;
		}
		// Enter in the search box opens the first payment.
		if (e.key === 'Enter' && t === searchBox && rows.length) {
			ledger.openTxn = rows[0].id;
			searchBox.blur();
			return;
		}
		// Up and down move between payments (Pennywise 1).
		if (!typing && (e.key === 'ArrowDown' || e.key === 'ArrowUp') && rows.length) {
			e.preventDefault();
			const i = rows.findIndex((r) => r.id === ledger.openTxn);
			const j = i < 0 ? 0 : Math.max(0, Math.min(rows.length - 1, i + (e.key === 'ArrowDown' ? 1 : -1)));
			ledger.openTxn = rows[j].id;
			requestAnimationFrame(() => document.querySelector('li.open')?.scrollIntoView({ block: 'nearest' }));
		}
		if (!typing && e.key === 'Escape' && ledger.openTxn) ledger.openTxn = null;
	}
</script>

<svelte:window onkeydown={key} />

<h1>Payments</h1>

<div class="page">
<section class="filters" class:side={wide}>
	<div class="search">
	<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="M20 20l-4.2-4.2" /></svg>
	<input
		bind:this={searchBox}
		bind:value={q}
		oninput={search}
		type="search"
		placeholder="Search payee, category or amount"
		aria-label="Search payments"
	/>
	</div>
	<div class="chips" role="group" aria-label="Filters">
		<div class="chip month">
			<button class="icon" aria-label="Previous month" onclick={() => set('month', addMonths(month || thisMonth(), -1))}
				><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 6l-6 6 6 6" /></svg></button
			>
			<select value={month} onchange={(e) => set('month', (e.target as HTMLSelectElement).value)} aria-label="Month">
				<option value="">All months</option>
				{#each Array.from({ length: 24 }, (_, i) => addMonths(thisMonth(), -i)) as mo (mo)}
					<option value={mo}>{monthLabel(mo)}</option>
				{/each}
				{#if month && month < addMonths(thisMonth(), -23)}<option value={month}>{monthLabel(month)}</option>{/if}
			</select>
			<button class="icon" aria-label="Next month" disabled={!month || month >= thisMonth()} onclick={() => set('month', addMonths(month, 1))}
				><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></button
			>
		</div>
		<select class="chip" class:on={!!account} value={account} onchange={(e) => set('account', (e.target as HTMLSelectElement).value)} aria-label="Account">
			<option value="">All accounts</option>
			{#each ledger.accounts as a (a.id)}<option value={a.id}>{a.name}</option>{/each}
		</select>
		<span class="chip-wrap" class:on={!!categoryId}>
			<CategorySelect value={categoryId} onchange={(v) => set('category', v)} none="All categories" />
		</span>
		<button class="chip" aria-pressed={review} onclick={() => set('review', review ? '' : '1')}>Needs review</button>
		<button class="chip" aria-pressed={transfer} onclick={() => set('transfer', transfer ? '' : 'suggested')}>Transfers?</button>
		<button class="chip" aria-pressed={refund} onclick={() => set('refund', refund ? '' : 'open')}>Refunds</button>
		<button class="chip" aria-pressed={dup} onclick={() => set('dup', dup ? '' : '1')}>Copies?</button>
{#if !wide}
		<button class="chip" aria-pressed={showMore || extra > 0} aria-expanded={showMore} onclick={() => ((showMore = !showMore), buzz('tap'))}>
			More filters{extra ? ` · ${extra}` : ''}
		</button>
		{/if}
	</div>
	{#if saved.length}
		<div class="chips saved" role="group" aria-label="Saved filters">
			{#each saved as s (s.name)}
				<span class="saved-chip" class:on={s.search === current}>
					<button onclick={() => useSaved(s)}>{s.name}</button>
					<button class="x" aria-label="Forget {s.name}" onclick={() => dropSaved(s)}>×</button>
				</span>
			{/each}
		</div>
	{/if}
	{#if showMore || wide}
		<div class="more-filters">
			<div class="chips" role="group" aria-label="Period">
				<button class="chip" onclick={() => period('30')}>Last 30 days</button>
				<button class="chip" onclick={() => period('month')}>This month</button>
				<button class="chip" onclick={() => period('fy')}>This FY</button>
			</div>
			<div class="two">
				<label>From<input type="date" value={from} onchange={(e) => set('from', (e.target as HTMLInputElement).value)} /></label>
				<label>To<input type="date" value={to} onchange={(e) => set('to', (e.target as HTMLInputElement).value)} /></label>
			</div>
			<div class="two">
				<label>At least ₹<input inputmode="decimal" placeholder="500, 2k" bind:value={minIn} onchange={() => set('min', minIn.trim())} /></label>
				<label>At most ₹<input inputmode="decimal" placeholder="1.5l" bind:value={maxIn} onchange={() => set('max', maxIn.trim())} /></label>
			</div>
			<div class="seg" role="group" aria-label="Direction">
				<button aria-pressed={!dir} onclick={() => set('dir', '')}>Both</button>
				<button aria-pressed={dir === 'out'} onclick={() => set('dir', 'out')}>Money out</button>
				<button aria-pressed={dir === 'in'} onclick={() => set('dir', 'in')}>Money in</button>
			</div>
			<div class="row">
				<button onclick={saveFilter}>Save this filter</button>
				<button onclick={exportCsv} disabled={exporting}>{exporting ? 'Exporting…' : 'Export CSV'}</button>
				{#if current}<button class="link" onclick={() => ((minIn = maxIn = q = ''), goto('/txns', { replace: true }))}>Clear all</button>{/if}
			</div>
		</div>
	{/if}
</section>

{#if error}<div class="error" role="alert">{error}</div>{/if}

{#if rows.length}
	{#if !selected}<p class="muted small hint">Press and hold a payment to pick several.</p>{/if}
	<TxnList {rows} {selected} onselect={toggle} />
	{#if more}<button class="more" use:nearEnd onclick={loadMore}>Show more</button>{/if}
{:else if !loading}
	<div class="empty">
		<p class="empty-title">{review || transfer || refund || dup ? 'All clear' : 'Nothing here'}</p>
		<p class="muted">
			{review ? 'Every payment has a category. Well done.' : transfer ? 'No transfer is waiting for you.' : refund ? 'No refund is waiting for you.' : dup ? 'No payment looks like a copy.' : 'No payments match these filters.'}
		</p>
	</div>
{/if}
</div>

{#if selected}
	<div class="selbar" role="toolbar" aria-label="Selected payments">
		<strong>{selected.size} picked</strong>
		{#if selected.size < rows.length}<button onclick={selectAll}>All</button>{/if}
		<button class="primary" disabled={busy} onclick={() => ((picking = true), buzz('tap'))}>Category</button>
		<button disabled={busy} onclick={() => bulk('txn.review_many', { reviewed: true }, `${selected!.size} marked reviewed`)}>Reviewed</button>
		<button class="icon" aria-label="Stop picking" onclick={() => ((selected = null), buzz('tap'))}
			><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg></button
		>
	</div>
{/if}
{#if picking && selected}
	<Sheet title="Category for {selected.size} payments" onclose={() => (picking = false)}>
		<CategoryPicker
			value=""
			direction={rows.filter((r) => selected!.has(r.id)).every((r) => r.amount_minor > 0) ? 'in' : 'out'}
			onchange={(v) => bulk('txn.categorise_many', { category_id: v || null }, `Category set on ${selected!.size} payments`)}
		/>
	</Sheet>
{/if}

<style>
	.hint {
		margin: var(--s-1) 0 0;
	}
	.saved {
		margin-top: 0;
	}
	.saved-chip {
		display: inline-flex;
		align-items: center;
		border-radius: 999px;
		background: var(--surface);
		font-size: var(--t-sm);
		font-weight: 600;
	}
	.saved-chip.on {
		outline: 2px solid var(--accent-ink);
	}
	.saved-chip button {
		background: none;
		min-height: 40px;
		padding: 0 var(--s-2) 0 var(--s-4);
	}
	.saved-chip .x {
		padding: 0 var(--s-3) 0 var(--s-1);
		color: var(--muted);
	}
	.more-filters {
		display: grid;
		gap: var(--s-3);
		padding: var(--s-3);
		border-radius: var(--radius);
		background: var(--surface);
	}
	.more-filters .chips {
		margin: 0;
		padding: 0;
	}
	.more-filters .chip {
		background: var(--raised);
	}
	.two {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--s-2);
	}
	.two label {
		display: grid;
		gap: 4px;
		font-size: var(--t-sm);
		color: var(--muted);
	}
	.link {
		background: none;
		color: var(--accent-ink);
	}
	.selbar {
		position: fixed;
		left: var(--s-3);
		right: var(--s-3);
		bottom: calc(var(--tabbar, 72px) + env(safe-area-inset-bottom) + var(--s-2));
		z-index: 30;
		display: flex;
		align-items: center;
		gap: var(--s-2);
		padding: var(--s-2) var(--s-3);
		border-radius: 999px;
		background: var(--raised);
		box-shadow: 0 8px 24px rgb(0 0 0 / 0.35);
	}
	.selbar strong {
		flex: 1;
		white-space: nowrap;
	}
	.selbar button {
		white-space: nowrap;
		min-height: 44px;
		padding: 0 var(--s-3);
	}
	h1 {
		margin-bottom: var(--s-3);
	}
	@media (min-width: 1240px) {
		.page {
			display: grid;
			grid-template-columns: 260px minmax(0, 1fr);
			gap: 0 var(--s-6);
			align-items: start;
		}
		.page > :not(.filters) {
			grid-column: 2;
		}
		.filters.side {
			grid-row: 1 / span 20;
			position: sticky;
			top: var(--s-4);
			max-height: calc(100dvh - var(--s-6));
			overflow-y: auto;
			padding-right: var(--s-2);
		}
		.filters.side .chips {
			flex-wrap: wrap;
			overflow: visible;
		}
		.filters.side .two {
			grid-template-columns: 1fr;
		}
	}
	.filters {
		display: grid;
		gap: var(--s-2);
		margin-bottom: var(--s-1);
	}
	.search {
		position: relative;
	}
	.search svg {
		position: absolute;
		left: 14px;
		top: 50%;
		transform: translateY(-50%);
		width: 19px;
		height: 19px;
		color: var(--muted);
		pointer-events: none;
	}
	.search input {
		padding-left: 42px;
		border-radius: 999px;
	}
	/* One row of filter chips that scrolls sideways (DESIGN.md §6). */
	.chips {
		display: flex;
		gap: var(--s-2);
		overflow-x: auto;
		scrollbar-width: none;
		margin: 0 calc(-1 * var(--side));
		padding: 2px var(--side);
		scroll-padding: 0 var(--side);
	}
	.chips::-webkit-scrollbar {
		display: none;
	}
	.chips > :global(*) {
		flex: none;
	}
	.chip-wrap {
		display: flex;
	}
	.chips :global(select),
	.chip {
		width: auto;
		max-width: min(240px, 70vw);
		border-radius: 999px;
		min-height: 40px;
		height: 40px;
		background: var(--surface);
		border: 0;
		color: var(--fg);
		font-size: var(--t-sm);
		font-weight: 600;
		padding: 0 var(--s-4);
	}
	.chips :global(select) {
		padding-right: var(--s-6);
	}
	.on :global(select),
	select.on,
	button.chip[aria-pressed='true'] {
		background: var(--accent);
		color: var(--on-accent);
	}
	.month {
		display: flex;
		align-items: center;
		padding: 0;
	}
	.month select {
		background: transparent;
		padding: 0 var(--s-1);
		max-width: 10em;
		height: 40px;
		min-height: 40px;
		text-align: center;
	}
	.month .icon {
		min-height: 40px;
		min-width: 40px;
	}
	.month .icon svg {
		width: 18px;
		height: 18px;
	}
	.more {
		width: 100%;
		margin-top: var(--s-4);
	}
</style>
