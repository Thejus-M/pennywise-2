<script lang="ts">
	// Items: every item name bought on a bill, what each shop charged (per kg, l or each), its category,
	// and its price history. Data: snapshot.goods (txdb/goods.py). Filters and the open item live in the URL.
	// Wide: one dense table; a row opens in place with its shops, latest purchases and price history.
	// Phone: cards, and the item opens as its own page.
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { tick } from 'svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import Header from '#lib/sections/Header.svelte';
	import Chip from '#lib/ui/Chip.svelte';
	import { press } from '#lib/motion.ts';
	import {
		SORTS,
		UNCATEGORIZED,
		UNCATEGORIZED_LABEL,
		allShops,
		categoryList,
		filterGoods,
		formatQty,
		goodCategory,
		goodStats,
		parseGoodsParams,
		recentPurchases,
		relativeDay,
		shopName,
		shopNameMap,
		sortGoods,
		sparkPath,
		trendPoints,
		type Good,
		type GoodStats
	} from '#lib/goods.ts';

	const all: Good[] = $derived(store.goods ?? []);
	const params = $derived(parseGoodsParams(new URLSearchParams(page.url.search)));
	const selectedKey = $derived(new URLSearchParams(page.url.search).get('key') ?? '');
	const selected = $derived(all.find((g) => g.key === selectedKey) ?? null);
	const tree = $derived(categoryList(all));
	const shops = $derived(allShops(all));
	const names = $derived(shopNameMap(all));
	const rows = $derived(sortGoods(filterGoods(all, params), params.sort));
	const stats = $derived(new Map(all.map((g) => [g.key, goodStats(g)])));
	const st = (g: Good): GoodStats => stats.get(g.key) ?? goodStats(g);
	const activeCount = $derived([params.category, params.shop, params.query].filter(Boolean).length + (params.sort !== 'name' ? 1 : 0));
	const shown = $derived.by(() => {
		let spend = 0;
		let known = true;
		for (const g of rows) {
			const s = st(g).totalSpend;
			if (s == null) known = false;
			else spend += s;
		}
		return { spend, known };
	});

	let sheetOpen = $state(false);
	let mergeInto = $state('');
	let mergeOpen = $state(false);
	let pushed = false;
	let searchEl = $state<HTMLInputElement>();

	// The URL holds the filters and the open item. Changing a filter replaces the entry, so Back
	// does not step through every keystroke.
	function setParams(changes: Record<string, string>, opts: { open?: string | null } = {}) {
		const u = new URL(page.url.href);
		for (const [k, v] of Object.entries(changes)) {
			if (v) u.searchParams.set(k, v);
			else u.searchParams.delete(k);
		}
		if (opts.open !== undefined) {
			if (opts.open) u.searchParams.set('key', opts.open);
			else u.searchParams.delete('key');
		}
		return goto(u.pathname + u.search, { replaceState: true });
	}

	// Phone: opening an item adds a history entry, so Back returns to the list. Wide: the row opens in place.
	function open(key: string) {
		mergeOpen = false;
		mergeInto = '';
		if (!store.wide && key && !selectedKey) {
			pushed = true;
			const u = new URL(page.url.href);
			u.searchParams.set('key', key);
			return goto(u.pathname + u.search);
		}
		return setParams({}, { open: key });
	}
	function toggle(key: string) {
		return open(selectedKey === key ? '' : key);
	}
	function closeDetail() {
		if (!store.wide && pushed) {
			pushed = false;
			history.back();
			return;
		}
		return setParams({}, { open: null });
	}

	function setCategory(g: Good, value: string) {
		store.write(['goods-set-category', g.key, value]);
	}
	function merge(g: Good) {
		const target = mergeInto.trim();
		if (!target || target === g.key) return;
		store.write(['goods-merge', g.key, target]);
		mergeInto = '';
		mergeOpen = false;
		setParams({}, { open: target });
	}

	// Wide keys: / focuses search, ↑ and ↓ move the open row, Esc closes it.
	async function keys(e: KeyboardEvent) {
		if (!store.wide) return;
		const t = e.target as HTMLElement | null;
		const typing = t instanceof HTMLInputElement || t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement;
		if ((e.key === '/' && !typing) || (e.key === 'f' && (e.ctrlKey || e.metaKey))) {
			e.preventDefault();
			searchEl?.focus();
			searchEl?.select();
		} else if (e.key === 'Escape' && !typing && selectedKey) {
			closeDetail();
		} else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && !typing && rows.length) {
			e.preventDefault();
			const i = rows.findIndex((g) => g.key === selectedKey);
			const next = e.key === 'ArrowDown' ? Math.min(rows.length - 1, i + 1) : Math.max(0, i < 0 ? 0 : i - 1);
			await open(rows[next].key);
			await tick();
			const btn = document.querySelector<HTMLElement>(`[data-key="${CSS.escape(rows[next].key)}"]`);
			btn?.focus({ preventScroll: true });
			btn?.closest('tr')?.scrollIntoView({ block: 'nearest' });
		}
	}

	const rupees = (n: number | null | undefined) => (n == null ? '–' : '₹' + M.formatGrouped(Math.round(n)));
	const exact = (n: number | null | undefined) => (n == null ? '–' : '₹' + M.formatGrouped(Math.round(n * 100) / 100));
	const unitOf = (g: Good) => (g.unit && g.unit !== 'each' ? g.unit : 'each');
	const perUnit = (g: Good, n: number | null | undefined) => (n == null ? '–' : rupees(n) + '/' + unitOf(g));
	const day = (d: string | null | undefined) => (d ? M.formatDate(d) : '–');
	const ago = (d: string | null | undefined) => relativeDay(d, store.today);
	const pct = (c: number | null) => (c == null ? '–' : (c > 0 ? '+' : c < 0 ? '−' : '') + Math.abs(Math.round(c * 100)) + '%');
	const sn = (s: string | null | undefined) => (s ? shopName(s, names) : '–');

	// The big trend in an open item: one dot per purchase, oldest on the left.
	const W = 320;
	const H = 110;
	function trendOf(g: Good) {
		const pts = trendPoints(g.history);
		if (pts.length < 2) return { pts: [] as { x: number; y: number; p: (typeof pts)[number] }[], line: '', area: '' };
		const vals = pts.map((p) => p.price);
		const lo = Math.min(...vals);
		const hi = Math.max(...vals);
		const out = pts.map((p, i) => ({
			x: 8 + (i / (pts.length - 1)) * (W - 16),
			y: hi > lo ? H - 14 - ((p.price - lo) / (hi - lo)) * (H - 28) : H / 2,
			p
		}));
		const line = out.map((o, i) => `${i ? 'L' : 'M'}${o.x.toFixed(1)},${o.y.toFixed(1)}`).join('');
		return { pts: out, line, area: `${line}L${out[out.length - 1].x.toFixed(1)},${H}L${out[0].x.toFixed(1)},${H}Z` };
	}

	function catChip(name: string) {
		setParams({ cat: params.category === name ? '' : name });
	}
	function clearAll() {
		setParams({ q: '', cat: '', shop: '', sort: '' });
	}
</script>

<svelte:window onkeydown={keys} />
<svelte:head><title>Items · pennywise</title></svelte:head>

{#snippet filters()}
	<div class="fgroup">
		<span class="cap">Sort</span>
		<div class="chips">
			{#each SORTS as s (s.id)}
				<Chip active={params.sort === s.id} onclick={() => setParams({ sort: s.id === 'name' ? '' : s.id })}>{s.label}</Chip>
			{/each}
		</div>
	</div>
	<div class="fgroup">
		<span class="cap">Category</span>
		<div class="chips">
			<Chip active={!params.category} onclick={() => setParams({ cat: '' })}>All</Chip>
			{#each tree.categories as c (c.name)}
				<Chip active={params.category === c.name} onclick={() => catChip(c.name)}>{c.name} <span class="n">{c.n}</span></Chip>
			{/each}
			{#if tree.uncategorized}
				<Chip active={params.category === UNCATEGORIZED} title="Items with no category" onclick={() => catChip(UNCATEGORIZED)}>
					{UNCATEGORIZED_LABEL} <span class="n">{tree.uncategorized}</span>
				</Chip>
			{/if}
		</div>
	</div>
	<div class="fgroup">
		<span class="cap">Shop</span>
		<div class="chips">
			<Chip active={!params.shop} onclick={() => setParams({ shop: '' })}>All shops</Chip>
			{#each shops as s (s)}
				<Chip active={params.shop === s} onclick={() => setParams({ shop: params.shop === s ? '' : s })}>{sn(s)}</Chip>
			{/each}
		</div>
	</div>
{/snippet}

<!-- The low to high range with a tick at the last price. Green near the low, coral near the high. -->
{#snippet range(g: Good, s: GoodStats)}
	<span class="range" title="Low {exact(s.min)} · high {exact(s.max)} · last {exact(g.lastPrice)} per {unitOf(g)}">
		{#if s.max > s.min}
			<span class="track"><i class="tick" class:hi={s.pos > 0.66} class:lo={s.pos < 0.34} style="left: {(s.pos * 100).toFixed(1)}%"></i></span>
			<span class="num rtext">{rupees(s.min)}–{M.formatGrouped(Math.round(s.max))}</span>
		{:else}
			<span class="none">–</span>
		{/if}
	</span>
{/snippet}

{#snippet spark(g: Good, w: number, h: number)}
	{@const p = sparkPath(g.history, w, h)}
	{#if p.d}
		<svg class="spark" viewBox="0 0 {w} {h}" width={w} height={h} aria-hidden="true">
			<path d={p.d} />
			{#if p.last}<circle cx={p.last.x} cy={p.last.y} r="2" />{/if}
		</svg>
	{:else}
		<span class="none">–</span>
	{/if}
{/snippet}

{#snippet delta(c: number | null)}
	<span class="num delta" class:up={c != null && c > 0.005} class:down={c != null && c < -0.005}>{pct(c)}</span>
{/snippet}

<!-- An open item: shops, latest purchases with their bills, the price history, and the item's settings. -->
{#snippet breakdown(g: Good)}
	{@const s = st(g)}
	{@const tr = trendOf(g)}
	<div class="bd">
		<section class="bd-shops" aria-label="Price at each shop">
			<h3>At each shop</h3>
			<table class="tbl mini">
				<thead><tr><th>Shop</th><th class="r">Buys</th><th class="r">Last</th><th class="r">Avg</th><th class="r">Low</th><th class="r">High</th></tr></thead>
				<tbody>
					{#each g.shops as x (x.shop)}
						<tr class:best={x.shop === g.cheapest && g.shops.length > 1}>
							<td>
								{sn(x.shop)}
								{#if x.shop === g.cheapest && g.shops.length > 1}<span class="tag good">cheapest</span>{/if}
								<span class="sub"> · {ago(x.lastDate)}</span>
							</td>
							<td class="r num">{x.count}</td>
							<td class="r num">{rupees(x.last)}</td>
							<td class="r num">{rupees(x.avg)}</td>
							<td class="r num">{rupees(x.min)}</td>
							<td class="r num">{rupees(x.max)}</td>
						</tr>
					{/each}
				</tbody>
			</table>
			{#if s.saving}
				<p class="hint good">Buying at {sn(g.cheapest)} instead of {sn(s.lastShop)} saves about {rupees(s.saving)} per {unitOf(g)}.</p>
			{/if}
		</section>

		<section class="bd-buys" aria-label="Latest purchases">
			<h3>Latest purchases <span class="sub">{s.count} in all{s.firstDate ? ` since ${day(s.firstDate)}` : ''}</span></h3>
			<table class="tbl mini">
				<thead><tr><th>Date</th><th>Shop</th><th class="r">Qty</th><th class="r">Paid</th><th class="r">Per {unitOf(g)}</th><th><span class="sr">Bill</span></th></tr></thead>
				<tbody>
					{#each recentPurchases(g, 5) as p (p.receipt + ':' + p.line)}
						<tr>
							<td class="sub">{day(p.date)}</td>
							<td>{sn(p.shop)}</td>
							<td class="r num">{formatQty(p.qty, g.unit)}</td>
							<td class="r num">{rupees(p.amount)}</td>
							<td class="r num">{rupees(p.price)}</td>
							<td class="r"><a class="bill" href="/receipts?id={encodeURIComponent(p.receipt)}" title="Open the bill from {day(p.date)}">Bill</a></td>
						</tr>
					{/each}
				</tbody>
			</table>
		</section>

		<section class="bd-trend" aria-label="Price history">
			<h3>Price history {#if s.change != null}{@render delta(s.change)} <span class="sub">since first</span>{/if}</h3>
			{#if tr.pts.length}
				<svg class="trend" viewBox="0 0 {W} {H}" role="img" aria-label="Price of {g.name} over time, from {exact(trendPoints(g.history)[0].price)} to {exact(g.lastPrice)} per {unitOf(g)}">
					<path class="area" d={tr.area} />
					<path class="line" d={tr.line} />
					{#each tr.pts as o, i (i)}
						<circle cx={o.x} cy={o.y} r="3.5"><title>{day(o.p.date)} · {sn(o.p.shop)} · {exact(o.p.price)} per {unitOf(g)}</title></circle>
					{/each}
				</svg>
				<p class="sub axis"><span>{day(trendPoints(g.history)[0].date)}</span><span>{day(trendPoints(g.history).at(-1)?.date)}</span></p>
			{:else}
				<p class="muted">One purchase so far. The trend shows from the second one.</p>
			{/if}

			<div class="settings">
				<label class="field">
					<span class="cap">Category</span>
					<select value={g.category ?? ''} onchange={(e) => setCategory(g, (e.currentTarget as HTMLSelectElement).value)}>
						<option value="">{UNCATEGORIZED_LABEL}</option>
						{#each tree.categories as c (c.name)}<option value={c.name}>{c.name}</option>{/each}
					</select>
				</label>
				<div class="merge">
					<button class="linkish" onclick={() => (mergeOpen = !mergeOpen)} aria-expanded={mergeOpen}>Merge into another item</button>
					{#if mergeOpen}
						<p class="sub">Later bills with this name go to the other item.</p>
						<div class="row">
							<input list="goods-keys" placeholder="Other item name" aria-label="Merge into" bind:value={mergeInto} />
							<datalist id="goods-keys">
								{#each all.filter((x) => x.key !== g.key) as x (x.key)}<option value={x.key}></option>{/each}
							</datalist>
							<button class="btn small" onclick={() => merge(g)} disabled={!mergeInto.trim()}>Merge</button>
						</div>
					{/if}
				</div>
			</div>
		</section>
	</div>
{/snippet}

<main class="page" class:wide={store.wide}>
	{#if !store.wide && !selected}<Header back />{/if}

	{#if !store.snap}
		<p class="muted">Loading items…</p>
	{:else if !all.length}
		<header class="top"><h1>Items</h1></header>
		<section class="card empty">
			<p>No items yet.</p>
			<p class="sub">Items come from Food Out and Groceries bills. File a bill in one of them to see its items.</p>
		</section>
	{:else if store.wide}
		<header class="top">
			<h1>Items</h1>
			<span class="sub" aria-live="polite">
				{rows.length} of {all.length}{#if shown.known && shown.spend}{' · '}<span class="num">{rupees(shown.spend)}</span> spent{/if}
			</span>
			<label class="search">
				<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4 4" /></svg>
				<input bind:this={searchEl} type="search" placeholder="Search items" aria-label="Search items" value={params.query}
					oninput={(e) => setParams({ q: (e.currentTarget as HTMLInputElement).value })} />
			</label>
		</header>
		<div class="desk">
			<aside class="card side" aria-label="Filter items">
				{@render filters()}
				{#if activeCount}<button class="linkish" onclick={clearAll}>Clear filters</button>{/if}
			</aside>
			<section class="card list" aria-label="Items">
				{#if !rows.length}
					<p class="muted">No item matches these filters.</p>
				{:else}
					<table class="tbl items">
						<thead>
							<tr>
								<th class="grow">Item</th>
								<th class="c-cat">Category</th>
								<th class="r">Last price</th>
								<th class="r c-chg" title="Change from the first to the last price">Change</th>
								<th class="c-range">Low to high</th>
								<th class="c-trend">Trend</th>
								<th>Last bought</th>
								<th>Cheapest at</th>
								<th class="r" title="Purchases">Buys</th>
								<th class="r c-qty">Qty</th>
								<th class="r">Spent</th>
								<th class="c-x"><span class="sr">Open</span></th>
							</tr>
						</thead>
						<tbody>
							{#each rows as g (g.key)}
								{@const s = st(g)}
								{@const on = g.key === selectedKey}
								<tr class="click" class:on onclick={() => toggle(g.key)}>
									<td class="grow">
										<button class="name" data-key={g.key} aria-expanded={on} onclick={(e) => { e.stopPropagation(); toggle(g.key); }}>{g.name}</button>
									</td>
									<td class="c-cat sub" class:unset={!g.category}>{goodCategory(g)}</td>
									<td class="r num strong">{perUnit(g, g.lastPrice)}</td>
									<td class="r c-chg">{@render delta(s.change)}</td>
									<td class="c-range">{@render range(g, s)}</td>
									<td class="c-trend">{@render spark(g, 64, 18)}</td>
									<td><span class="cell"><span class="shop" title={sn(s.lastShop)}>{sn(s.lastShop)}</span><span class="sub">{ago(g.lastDate)}</span></span></td>
									<td>
										<span class="cell">
											{#if g.shops.length > 1}
												<span class="shop" title={sn(g.cheapest)}>{sn(g.cheapest)}</span><span class="num sub">{rupees(s.cheapestPrice)}</span>
												{#if s.saving}<span class="tag good" title="Per {unitOf(g)}, against where it was last bought">−{rupees(s.saving)}</span>{/if}
											{:else}
												<span class="none" title="Bought at one shop only">one shop</span>
											{/if}
										</span>
									</td>
									<td class="r num">{s.count}</td>
									<td class="r num c-qty">{formatQty(s.totalQty, g.unit)}</td>
									<td class="r num">{rupees(s.totalSpend)}</td>
									<td class="c-x"><svg class="chev" class:open={on} viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg></td>
								</tr>
								{#if on}
									<tr class="exp">
										<td colspan="12">
											<div class="fold open"><div>{@render breakdown(g)}</div></div>
										</td>
									</tr>
								{/if}
							{/each}
						</tbody>
					</table>
				{/if}
			</section>
		</div>
	{:else if selected}
		{@const s = st(selected)}
		<div class="phonedetail card">
			<div class="dhead">
				<div>
					<h2>{selected.name}</h2>
					<span class="sub">{goodCategory(selected)} · {s.count} purchase{s.count === 1 ? '' : 's'}</span>
				</div>
				<button class="btn ghost small" onclick={closeDetail} aria-label="Back to items">Back</button>
			</div>
			<div class="headline">
				<span class="big num">{perUnit(selected, selected.lastPrice)}</span>
				{@render delta(s.change)}
				<span class="sub">at {sn(s.lastShop)}, {ago(selected.lastDate)}</span>
			</div>
			<dl class="facts">
				<div><dt>Low to high</dt><dd>{@render range(selected, s)}</dd></div>
				<div><dt>Spent</dt><dd class="num">{rupees(s.totalSpend)}</dd></div>
				<div><dt>Bought</dt><dd class="num">{formatQty(s.totalQty, selected.unit)}</dd></div>
			</dl>
			{@render breakdown(selected)}
		</div>
	{:else}
		<header class="top">
			<h1>Items</h1>
			<span class="sub" aria-live="polite">{rows.length} of {all.length}</span>
			<button class="btn ghost small" onclick={() => (sheetOpen = true)} aria-haspopup="dialog">
				Filter{#if activeCount} <span class="n">{activeCount}</span>{/if}
			</button>
		</header>
		<label class="search full">
			<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4 4" /></svg>
			<input type="search" placeholder="Search items" aria-label="Search items" value={params.query}
				oninput={(e) => setParams({ q: (e.currentTarget as HTMLInputElement).value })} />
		</label>
		{#if activeCount}
			<div class="chips active">
				{#if params.category}<Chip active onclick={() => setParams({ cat: '' })}>{params.category} ×</Chip>{/if}
				{#if params.shop}<Chip active onclick={() => setParams({ shop: '' })}>{sn(params.shop)} ×</Chip>{/if}
				{#if params.sort !== 'name'}<Chip active onclick={() => setParams({ sort: '' })}>{SORTS.find((s) => s.id === params.sort)?.label} ×</Chip>{/if}
			</div>
		{/if}
		{#if !rows.length}
			<p class="muted">No item matches these filters.</p>
		{:else}
			<ul class="cards">
				{#each rows as g (g.key)}
					{@const s = st(g)}
					<li>
						<button class="card item" onclick={() => open(g.key)} use:press>
							<span class="irow">
								<span class="iname">{g.name}</span>
								<span class="iprice num">{perUnit(g, g.lastPrice)}</span>
							</span>
							<span class="irow">
								<span class="isub">{goodCategory(g)}</span>
								{#if s.change != null}<span class="ispark">{@render spark(g, 56, 16)}{@render delta(s.change)}</span>{/if}
							</span>
							<span class="isub">Last at {sn(s.lastShop)} · {ago(g.lastDate)}</span>
							{#if g.shops.length > 1}
								<span class="isub">Cheapest at {sn(g.cheapest)} <span class="num">{rupees(s.cheapestPrice)}</span>{#if s.saving} <span class="tag good">−{rupees(s.saving)}</span>{/if}</span>
							{/if}
							<span class="isub">{s.count} buy{s.count === 1 ? '' : 's'}{#if s.totalSpend != null}{' · '}<span class="num">{rupees(s.totalSpend)}</span> spent{/if}</span>
						</button>
					</li>
				{/each}
			</ul>
		{/if}

		{#if sheetOpen}
			<button class="scrim" aria-label="Close filters" onclick={() => (sheetOpen = false)}></button>
			<div class="sheet" role="dialog" aria-modal="true" aria-label="Filter items">
				<div class="shead">
					<b>Filter</b>
					{#if activeCount}<button class="linkish" onclick={clearAll}>Clear</button>{/if}
				</div>
				{@render filters()}
				<button class="btn full" onclick={() => (sheetOpen = false)}>Show {rows.length} item{rows.length === 1 ? '' : 's'}</button>
			</div>
		{/if}
	{/if}
</main>

<style>
	.top { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 14px; margin: 8px 0 12px; }
	.top h1 { margin: 0; font-size: var(--fs-title); }
	.muted, .sub { color: var(--dim-2); }
	.n { opacity: 0.6; margin-left: 2px; }
	.cap { display: block; font-size: 11px; font-weight: 600; color: var(--dim-3); margin-bottom: 6px; }
	.fgroup { margin-bottom: 14px; }
	.chips { display: flex; flex-wrap: wrap; gap: 6px; }
	.chips.active { margin-bottom: 10px; }
	.linkish { background: none; border: 0; padding: 0; color: var(--accent-text, var(--accent)); cursor: pointer; font: inherit; font-weight: 600; }
	.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
	.empty p { margin: 4px 0; }

	/* Search: a full-pill field with the stroke magnifier inset (DESIGN.md Inputs). */
	.search { position: relative; display: block; margin-left: auto; flex: 0 1 300px; min-width: 180px; }
	.search.full { margin: 0 0 10px; }
	.search svg { position: absolute; left: 14px; top: 50%; width: 18px; height: 18px; transform: translateY(-50%); fill: none; stroke: var(--dim-3); stroke-width: 2; stroke-linecap: round; pointer-events: none; }
	.search input {
		display: block; width: 100%; box-sizing: border-box; height: 42px; padding: 0 16px 0 42px;
		border-radius: 21px; background: var(--surface); border: 1px solid transparent; outline: none;
	}
	.search input:focus { border-color: var(--accent); }
	.search input::placeholder { color: var(--dim-4); }

	/* Wide: filters | the table, full width. A row opens in place. */
	.desk { display: grid; gap: 12px; grid-template-columns: 220px minmax(0, 1fr); align-items: start; }
	.side { position: sticky; top: 12px; max-height: calc(100vh - 24px); overflow: auto; }
	.list { padding-top: 4px; container-type: inline-size; min-width: 0; }

	.items .grow { min-width: 140px; }
	.items td.grow { overflow: hidden; text-overflow: ellipsis; }
	.items tr.on > td { background: var(--row-selected); }
	.items tr.on > td:first-child { box-shadow: inset 2px 0 0 var(--accent); }
	.name {
		all: unset; cursor: pointer; font-weight: 600; color: var(--fg);
		display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 100%;
		text-transform: capitalize; border-radius: var(--r-sm);
	}
	.name:focus-visible { outline: 2px solid var(--focus-ring, var(--accent)); outline-offset: 2px; }
	.strong { color: var(--fg); font-weight: 600; }
	.unset { color: var(--dim-4); }
	.cell { display: flex; align-items: baseline; gap: 6px; max-width: 230px; }
	.cell .shop { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
	.cell > :not(.shop) { flex: none; }
	.items th:first-child, .items td:first-child { padding-left: 10px; }
	.items th:last-child, .items td:last-child { padding-right: 8px; }
	.c-x { width: 20px; }
	.chev { width: 16px; height: 16px; fill: none; stroke: var(--dim-3); stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; transition: transform var(--t-fast) var(--ease-out); vertical-align: middle; }
	.chev.open { transform: rotate(90deg); stroke: var(--accent); }

	.delta { color: var(--dim-3); font-size: 12px; }
	.delta.up { color: var(--debit); }
	.delta.down { color: var(--credit); }

	.range { display: inline-flex; align-items: center; gap: 8px; }
	.track { position: relative; display: inline-block; width: 48px; height: 6px; border-radius: 3px; background: var(--track); }
	.tick { position: absolute; top: -2px; width: 3px; height: 10px; margin-left: -1.5px; border-radius: 2px; background: var(--dim-1); }
	.tick.lo { background: var(--credit); }
	.tick.hi { background: var(--debit); }
	.rtext { font-size: 12px; color: var(--dim-2); }

	.spark { display: inline-block; vertical-align: middle; overflow: visible; }
	.spark path { fill: none; stroke: var(--accent); stroke-width: 1.5; stroke-linejoin: round; stroke-linecap: round; }
	.spark circle { fill: var(--accent); }
	.none { color: var(--dim-4); }

	.tag { display: inline-block; font-size: 11px; font-weight: 700; padding: 1px 7px; border-radius: var(--r-sm); line-height: 1.5; }
	.tag.good { color: var(--credit); background: color-mix(in srgb, var(--credit) 16%, transparent); }

	/* The table sheds its least needed columns as it narrows. */
	@container (max-width: 1240px) { .c-qty, .c-trend { display: none; } }
	@container (max-width: 1080px) { .c-cat, .c-range { display: none; } }
	@container (max-width: 900px) { .c-chg { display: none; } }

	/* An open row: three panes under the row, on the ground tone. */
	.items tr.exp > td { height: auto; padding: 0; background: var(--row-selected); white-space: normal; }
	.bd {
		display: grid; gap: 12px 20px; padding: 12px 12px 16px;
		grid-template-columns: minmax(0, 1.1fr) minmax(0, 1.1fr) minmax(240px, 0.9fr);
		margin: 0 0 4px; border-radius: var(--r-md); background: var(--bg);
	}
	@container (max-width: 1080px) {
		.bd { grid-template-columns: minmax(0, 1fr) minmax(0, 1fr); }
		.bd-trend { grid-column: 1 / -1; display: grid; grid-template-columns: minmax(0, 420px) minmax(200px, 1fr); gap: 0 24px; align-items: start; }
		.bd-trend h3 { grid-column: 1 / -1; }
		.bd-trend .settings { grid-column: 2; grid-row: 2 / span 2; margin-top: 0; }
	}
	.bd h3 { display: flex; align-items: baseline; gap: 6px; margin: 2px 0 6px; font-size: 13px; font-weight: 700; color: var(--dim-1); }
	.bd h3 .sub { font-weight: 400; font-size: 12px; }
	.mini td, .mini th { white-space: nowrap; }
	.mini td { height: 30px; font-size: 12px; }
	.mini tr.best td { color: var(--fg); }
	.hint { margin: 8px 0 0; font-size: 12px; }
	.hint.good { color: var(--credit); }
	.bill { color: var(--accent-text, var(--accent)); font-weight: 600; text-decoration: none; font-size: 12px; }
	.bill:hover { text-decoration: underline; text-underline-offset: 3px; }
	.bill:focus-visible { outline: 2px solid var(--focus-ring, var(--accent)); outline-offset: 2px; border-radius: var(--r-xs); }
	.trend { width: 100%; max-width: 460px; height: auto; display: block; }
	.trend .line { fill: none; stroke: var(--accent); stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; }
	.trend .area { fill: var(--accent); opacity: 0.12; }
	.trend circle { fill: var(--accent); stroke: var(--bg); stroke-width: 1.5; }
	.axis { display: flex; justify-content: space-between; margin: 4px 0 0; font-size: 11px; }
	.settings { display: grid; gap: 10px; margin-top: 12px; }
	.field { display: flex; flex-direction: column; }
	.field select {
		height: 36px; padding: 0 10px; border-radius: var(--r-md); border: 1px solid transparent;
		background: var(--raised); color: var(--fg); cursor: pointer;
	}
	.field select:hover { background: var(--fill-hover); }
	.field select:focus-visible { outline: 2px solid var(--focus-ring, var(--accent)); outline-offset: 2px; }
	.merge input { height: 36px; padding: 0 12px; border-radius: var(--r-md); border: 1px solid transparent; background: var(--raised); color: var(--fg); }
	.merge input:focus { border-color: var(--accent); outline: none; }
	.merge .row { display: flex; gap: 8px; margin-top: 6px; }
	.merge input { flex: 1; min-width: 0; }
	.merge .sub { margin: 6px 0 0; font-size: 12px; }

	/* Phone and tablet: cards, a sheet for filters, the item as its own page. */
	.cards { list-style: none; padding: 0; margin: 0; display: grid; gap: 10px; grid-template-columns: repeat(auto-fill, minmax(min(100%, 260px), 1fr)); }
	.item { display: grid; gap: 4px; width: 100%; text-align: left; cursor: pointer; color: inherit; font: inherit; border: 0; }
	.irow { display: flex; justify-content: space-between; align-items: center; gap: 8px; }
	.iname { font-weight: 600; text-transform: capitalize; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.iprice { font-weight: 600; white-space: nowrap; }
	.ispark { display: inline-flex; align-items: center; gap: 6px; }
	.isub { color: var(--dim-2); font-size: 12px; }
	.scrim { position: fixed; inset: 0; background: var(--scrim); border: 0; z-index: 20; }
	.sheet {
		position: fixed; left: 0; right: 0; bottom: 0; z-index: 21; max-height: 85vh; overflow: auto;
		background: var(--raised); border-radius: 18px 18px 0 0; padding: 16px; box-sizing: border-box;
		padding-bottom: calc(16px + env(safe-area-inset-bottom));
	}
	.shead { display: flex; justify-content: space-between; align-items: center; margin-bottom: 10px; }
	.full { display: block; width: 100%; }
	.phonedetail { padding: 14px; }
	.phonedetail .bd { grid-template-columns: minmax(0, 1fr); padding: 0; background: none; margin-top: 12px; }
	.phonedetail .bd > section { min-width: 0; }
	.phonedetail .mini td:nth-child(-n + 2) { white-space: normal; }
	.phonedetail .mini td { height: auto; padding-top: 6px; padding-bottom: 6px; }
	.phonedetail .trend { max-width: 100%; }
	.phonedetail .bd-trend { grid-column: auto; }
	.dhead { display: flex; justify-content: space-between; align-items: flex-start; gap: 8px; }
	.dhead h2 { margin: 0; font-size: var(--fs-subtitle); text-transform: capitalize; }
	.headline { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px 10px; margin: 12px 0; }
	.big { font-size: 20px; font-weight: 700; }
	.facts { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 8px; margin: 0; }
	.facts div { display: grid; gap: 2px; padding: 8px 10px; border-radius: var(--r-md); background: var(--chip); }
	.facts dt { font-size: 11px; font-weight: 600; color: var(--dim-3); }
	.facts dd { margin: 0; }
	.facts .range { flex-direction: column; align-items: flex-start; gap: 4px; }

	@media (pointer: coarse) {
		.chips :global(button), .item { min-height: 44px; }
		.bill { display: inline-block; padding: 12px 0; }
	}
	@media (max-width: 899px) {
		.desk { grid-template-columns: 1fr; }
		.side { display: none; }
	}
	@media (max-width: 380px) {
		.facts { grid-template-columns: 1fr 1fr; }
		.phonedetail .bd-shops .mini th:nth-child(4), .phonedetail .bd-shops .mini td:nth-child(4) { display: none; }
	}
</style>
