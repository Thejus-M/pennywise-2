<script lang="ts">
	// Items: every item name bought on a bill, what each shop charged (per kg, l or each), its category,
	// and its price history. Data: snapshot.goods (txdb/goods.py). Filters and the open item live in the URL.
	// Wide: one table; a row opens in place with its shops, purchases and price history. Phone: a list,
	// and the item opens as its own page. An item bought once has nothing to compare: it waits in a fold.
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { tick } from 'svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import Header from '#lib/sections/Header.svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import CategoryPicker from '#lib/sections/CategoryPicker.svelte';
	import Sheet from '#lib/split/Sheet.svelte';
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

	const several = $derived(rows.filter((g) => st(g).count > 1));
	const once = $derived(rows.filter((g) => st(g).count <= 1));
	let onceOpen = $state(false);
	// The fold is open when it is all there is, when the user looks for something, or when its item is open.
	const showOnce = $derived(onceOpen || !several.length || activeCount > 0 || once.some((g) => g.key === selectedKey));
	const listed = $derived(showOnce ? [...several, ...once] : several);

	// Two windows: the category of an item, and the item it is joined with.
	let naming = $state<Good | null>(null);
	let joining = $state<Good | null>(null);
	let find = $state('');
	let allBuys = $state(false);
	const found = $derived.by(() => {
		const words = find.trim().toLowerCase().split(/\s+/).filter(Boolean);
		return all.filter((x) => x.key !== joining?.key && words.every((w) => x.name.toLowerCase().includes(w))).slice(0, 40);
	});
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
		return goto(u.pathname + u.search, { replace: true, reset: false });
	}

	// Phone: opening an item adds a history entry, so Back returns to the list. Wide: the row opens in place.
	function open(key: string) {
		allBuys = false;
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
		const was = g.category ?? '';
		naming = null;
		if (value === was) return;
		store.write(['goods-set-category', g.key, value]);
		store.toast(value ? `${g.name} goes to ${value}.` : `${g.name} has no category now.`, '', undefined, 'goods', () => store.write(['goods-set-category', g.key, was]));
	}
	function join(g: Good, into: Good) {
		joining = null;
		store.write(['goods-merge', g.key, into.key]);
		setParams({}, { open: into.key });
		store.toast(`${g.name} is now part of ${into.name}.`, '', undefined, 'goods', () => separate(g.key));
	}
	function separate(key: string) {
		store.write(['goods-merge', key, '']);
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
		} else if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && !typing && listed.length) {
			e.preventDefault();
			const i = listed.findIndex((g) => g.key === selectedKey);
			const next = e.key === 'ArrowDown' ? Math.min(listed.length - 1, i + 1) : Math.max(0, i < 0 ? 0 : i - 1);
			await open(listed[next].key);
			await tick();
			const btn = document.querySelector<HTMLElement>(`[data-key="${CSS.escape(listed[next].key)}"]`);
			btn?.focus({ preventScroll: true });
			btn?.closest('tr')?.scrollIntoView({ block: 'nearest' });
		}
	}

	const rupees = (n: number | null | undefined) => (n == null ? '–' : '₹' + M.formatGrouped(Math.round(n)));
	const exact = (n: number | null | undefined) => (n == null ? '–' : '₹' + M.formatGrouped(Math.round(n * 100) / 100));
	const unitOf = (g: Good) => (g.unit && g.unit !== 'each' ? g.unit : 'each');
	const perUnit = (g: Good, n: number | null | undefined) => (n == null ? '–' : rupees(n) + (unitOf(g) === 'each' ? ' each' : '/' + unitOf(g)));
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
		// Each dot stands at its day: a year between two purchases looks like a year.
		const t = pts.map((p) => Date.parse(p.date ?? ''));
		const span = t[t.length - 1] - t[0];
		const at = (i: number) => (span > 0 && t.every(Number.isFinite) ? (t[i] - t[0]) / span : i / (pts.length - 1));
		const out = pts.map((p, i) => ({
			x: 8 + at(i) * (W - 16),
			y: hi > lo ? H - 14 - ((p.price - lo) / (hi - lo)) * (H - 28) : H / 2,
			p
		}));
		const line = out.map((o, i) => `${i ? 'L' : 'M'}${o.x.toFixed(1)},${o.y.toFixed(1)}`).join('');
		return { pts: out, line, area: `${line}L${out[out.length - 1].x.toFixed(1)},${H}L${out[0].x.toFixed(1)},${H}Z` };
	}

	function clearAll() {
		setParams({ q: '', cat: '', shop: '', sort: '' });
	}
</script>

<svelte:window onkeydown={keys} />
<svelte:head><title>Items · pennywise</title></svelte:head>

{#snippet filters()}
	<div class="filters" role="group" aria-label="Filter items">
		<label class="search">
			<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="m16 16 4 4" /></svg>
			<input bind:this={searchEl} type="search" placeholder="Search items" aria-label="Search items" value={params.query}
				oninput={(e) => setParams({ q: e.currentTarget.value })} />
		</label>
		<select class="sel" class:on={!!params.category} aria-label="Category" value={params.category} onchange={(e) => setParams({ cat: e.currentTarget.value })}>
			<option value="">All categories</option>
			{#each tree.categories as c (c.name)}<option value={c.name}>{c.name} ({c.n})</option>{/each}
			{#if tree.uncategorized}<option value={UNCATEGORIZED}>{UNCATEGORIZED_LABEL} ({tree.uncategorized})</option>{/if}
		</select>
		<select class="sel" class:on={!!params.shop} aria-label="Shop" value={params.shop} onchange={(e) => setParams({ shop: e.currentTarget.value })}>
			<option value="">All shops</option>
			{#each shops as x (x)}<option value={x}>{sn(x)}</option>{/each}
		</select>
		<select class="sel" class:on={params.sort !== 'name'} aria-label="Sort" value={params.sort} onchange={(e) => setParams({ sort: e.currentTarget.value === 'name' ? '' : e.currentTarget.value })}>
			{#each SORTS as x (x.id)}<option value={x.id}>{x.label}</option>{/each}
		</select>
		{#if activeCount}<Button kind="quiet" small onclick={clearAll}>Clear</Button>{/if}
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

{#snippet nothing()}
	<EmptyState title="No item matches" text="Try fewer words, or clear the filters.">
		<Button onclick={clearAll}>Clear the filters</Button>
	</EmptyState>
{/snippet}

{#snippet item(g: Good)}
	{@const s = st(g)}
	<li>
		<button class="item" onclick={() => open(g.key)}>
			<span class="iname">{g.name}</span>
			<span class="iprice num">{perUnit(g, g.lastPrice)}</span>
			<span class="isub">{sn(s.lastShop)} · {ago(g.lastDate)}</span>
			<span class="isub end">{#if s.count > 1}{@render delta(s.change)} · {s.count} buys{:else}{g.category ?? ''}{/if}</span>
			{#if s.saving}<span class="isub good">Cheaper at {sn(g.cheapest)}: {rupees(s.cheapestPrice)}</span>{/if}
		</button>
	</li>
{/snippet}

{#snippet row(g: Good)}
	{@const s = st(g)}
	{@const on = g.key === selectedKey}
	<tr class="click" class:on onclick={() => toggle(g.key)}>
		<td class="grow">
			<button class="name" data-key={g.key} aria-expanded={on} title={g.name} onclick={(e) => { e.stopPropagation(); toggle(g.key); }}>{g.name}</button>
			<span class="sub cat">{g.category ?? ''}</span>
		</td>
		<td class="r num strong">{perUnit(g, g.lastPrice)}</td>
		<td class="r c-chg">{#if s.count > 1}<span class="chg">{@render spark(g, 48, 16)}{@render delta(s.change)}</span>{/if}</td>
		<td><span class="cell"><span class="shop" title={sn(s.lastShop)}>{sn(s.lastShop)}</span><span class="sub">{ago(g.lastDate)}</span></span></td>
		<td class="c-cheap">
			{#if g.shops.length > 1}
				<span class="cell"><span class="shop" title={sn(g.cheapest)}>{sn(g.cheapest)}</span><span class="num sub">{rupees(s.cheapestPrice)}</span></span>
			{/if}
		</td>
		<td class="r num c-buys">{s.count}</td>
		<td class="r num c-spent">{rupees(s.totalSpend)}</td>
		<td class="c-x"><svg class="chev" class:open={on} viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg></td>
	</tr>
	{#if on}
		<tr class="exp"><td colspan="8">
			<svelte:boundary>
				{@render breakdown(g)}
				{#snippet failed()}<p class="sub note">This item could not be shown.</p>{/snippet}
			</svelte:boundary>
		</td></tr>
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
			<div class="tw"><table class="tbl mini">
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
			</table></div>
			{#if s.saving}
				<p class="hint good">Buying at {sn(g.cheapest)} instead of {sn(s.lastShop)} saves about {rupees(s.saving)} per {unitOf(g)}, on average.</p>
			{/if}
		</section>

		<section class="bd-buys" aria-label="Latest purchases">
			<h3>Latest purchases <span class="sub">{s.count} in all{s.firstDate ? ` since ${day(s.firstDate)}` : ''}</span></h3>
			<div class="tw"><table class="tbl mini">
				<thead><tr><th>Date</th><th>Shop</th><th class="r">Qty</th><th class="r">Paid</th><th class="r">Per {unitOf(g)}</th><th><span class="sr">Bill</span></th></tr></thead>
				<tbody>
					{#each recentPurchases(g, allBuys ? 10000 : 5) as p, i (i)}
						<tr>
							<td class="sub">{day(p.date)}</td>
							<td>{sn(p.shop)}</td>
							<td class="r num">{formatQty(p.qty, g.unit)}</td>
							<td class="r num">{rupees(p.amount)}</td>
							<td class="r num">{rupees(p.price)}</td>
							<td class="r"><button class="bill" title="Open the bill from {day(p.date)}" onclick={() => store.openViewer(p.receipt)}>Bill</button></td>
						</tr>
					{/each}
				</tbody>
			</table></div>
			{#if !allBuys && s.count > 5}<Button kind="quiet" small onclick={() => (allBuys = true)}>Show all {s.count}</Button>{/if}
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
				{#if s.max > s.min}<p class="sub hl"><span>High <b class="num">{exact(s.max)}</b></span><span>Low <b class="num">{exact(s.min)}</b></span></p>{/if}
				<p class="sub axis"><span>{day(trendPoints(g.history)[0].date)}</span><span>{day(trendPoints(g.history).at(-1)?.date)}</span></p>
			{:else}
				<p class="muted">One purchase so far. The trend shows from the second one.</p>
			{/if}

			<div class="settings">
				<Button kind="normal" small onclick={() => (naming = g)}>Category: {goodCategory(g)}</Button>
				<Button kind="normal" small onclick={() => ((joining = g), (find = ''))}>Join with another item</Button>
			</div>
			{#if g.joined?.length}
				<ul class="joined" aria-label="Joined names">
					{#each g.joined as k (k)}<li><span>Also: <b>{k}</b></span><Button kind="quiet" small onclick={() => separate(k)}>Separate</Button></li>{/each}
				</ul>
			{/if}
		</section>
	</div>
{/snippet}

<main class="page" class:wide={store.wide}>
	{#if !store.wide && !selected}<Header back />{/if}

	{#if !store.snap}
		<p class="muted">Loading items…</p>
	{:else if !all.length}
		<header class="top"><h1>Items</h1></header>
		<EmptyState title="No items yet" text="The items of every bill you add show here, with what each shop charged.">
			<Button kind="main" href="/receipts">Add a bill</Button>
		</EmptyState>
	{:else if store.wide}
		<header class="top">
			<h1>Items</h1>
			<span class="sub" aria-live="polite">
				{rows.length} of {all.length}{#if shown.known && shown.spend}{' · '}<span class="num">{rupees(shown.spend)}</span> spent{/if}
			</span>
		</header>
		{@render filters()}
		<section class="card list" aria-label="Items">
			{#if !rows.length}
				{@render nothing()}
			{:else}
				<table class="tbl items">
					<thead>
						<tr>
							<th class="grow">Item</th>
							<th class="r">Last price</th>
							<th class="r c-chg" title="From the first to the last price">Change</th>
							<th>Last bought</th>
							<th class="c-cheap">Cheapest on average</th>
							<th class="r c-buys">Buys</th>
							<th class="r c-spent">Spent</th>
							<th class="c-x"><span class="sr">Open</span></th>
						</tr>
					</thead>
					<tbody>
						{#each several as g (g.key)}{@render row(g)}{/each}
						{#if once.length && several.length && !activeCount}
							<tr class="more"><td colspan="8">
								<button aria-expanded={showOnce} onclick={() => (onceOpen = !showOnce)}><svg class="chev" class:open={showOnce} viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>Bought once · {once.length} item{once.length === 1 ? '' : 's'}</button>
							</td></tr>
						{/if}
						{#if showOnce}{#each once as g (g.key)}{@render row(g)}{/each}{/if}
					</tbody>
				</table>
				{#if !several.length && !activeCount}<p class="sub note">Prices compare from the second purchase of an item.</p>{/if}
			{/if}
		</section>
	{:else if selected}
		{@const s = st(selected)}
		<div class="phonedetail card">
			<div class="dhead">
				<div>
					<h2>{selected.name}</h2>
					<span class="sub">{goodCategory(selected)} · {s.count} purchase{s.count === 1 ? '' : 's'}</span>
				</div>
				<Button kind="quiet" onclick={closeDetail}>Back</Button>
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
		</header>
		{@render filters()}
		{#if !rows.length}
			{@render nothing()}
		{:else}
			<ul class="cards">
				{#each several as g (g.key)}{@render item(g)}{/each}
				{#if once.length && several.length && !activeCount}
					<li class="oncerow"><button aria-expanded={showOnce} onclick={() => (onceOpen = !showOnce)}><svg class="chev" class:open={showOnce} viewBox="0 0 24 24" aria-hidden="true"><path d="m9 6 6 6-6 6" /></svg>Bought once · {once.length} item{once.length === 1 ? '' : 's'}</button></li>
				{/if}
				{#if showOnce}{#each once as g (g.key)}{@render item(g)}{/each}{/if}
			</ul>
		{/if}
	{/if}
</main>

{#if naming}
	{@const g = naming}
	<Sheet title="Category" sub={g.name} onclose={() => (naming = null)}>
		<CategoryPicker amount={-1} current={g.category ?? ''} onpick={(c: string, sub: string) => setCategory(g, sub || c)} />
		{#if g.category}<Button kind="quiet" onclick={() => setCategory(g, '')}>No category</Button>{/if}
	</Sheet>
{/if}
{#if joining}
	{@const g = joining}
	<Sheet title="Join with another item" sub="Every bill with “{g.name}” counts for the item you pick, old and new." onclose={() => (joining = null)}>
		<input class="find" type="search" placeholder="Search items" aria-label="Search items" bind:value={find} />
		<ul class="found">
			{#each found as x (x.key)}
				<li><button onclick={() => join(g, x)}><span>{x.name}</span><span class="sub num">{perUnit(x, x.lastPrice)} · {st(x).count} buy{st(x).count === 1 ? '' : 's'}</span></button></li>
			{:else}<li class="sub note">No other item has these words.</li>{/each}
		</ul>
	</Sheet>
{/if}

<style>
	.page { max-width: var(--page-max); padding: 16px var(--page-pad) 96px; margin: 0 auto; box-sizing: border-box; }
	.top { display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 12px; margin: 4px 0 12px; }
	h1 { margin: 0; font-size: 24px; letter-spacing: -0.01em; }
	.muted, .sub { color: var(--dim-2); }
	.note { margin: 10px; font-size: 13px; }
	.good { color: var(--credit); }
	.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }

	.filters { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; margin-bottom: 12px; }
	.search { position: relative; flex: 1 1 220px; max-width: 360px; min-width: 0; }
	.search svg { position: absolute; left: 13px; top: 50%; width: 18px; height: 18px; transform: translateY(-50%); fill: none; stroke: var(--dim-2); stroke-width: 2; stroke-linecap: round; pointer-events: none; }
	.search input, .find { width: 100%; box-sizing: border-box; height: 40px; padding: 0 14px 0 40px; border-radius: var(--r-md); background: var(--surface); border: 1px solid var(--border-normal); color: var(--fg); font-size: 15px; }
	.find { padding-left: 14px; height: 44px; font-size: 16px; }
	.search input:focus, .find:focus { outline: 2px solid var(--focus); border-color: transparent; }
	.sel { height: 40px; min-width: 0; max-width: 190px; padding: 0 10px; border: 0; border-radius: var(--r-md); background: var(--chip); color: var(--fg); font: 600 13px var(--sans); cursor: pointer; text-overflow: ellipsis; }
	.sel.on { background: var(--accent-container); color: var(--accent-text); }
	.sel:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
	.sel option { background: var(--raised); color: var(--fg); }

	.list { padding: 4px 0 0; container-type: inline-size; min-width: 0; }
	.items { width: 100%; }
	.items .grow { width: 34%; max-width: 0; min-width: 160px; }
	.items td.grow { white-space: nowrap; overflow: hidden; }
	.items tr.on > td { background: var(--row-selected); }
	.items th:first-child, .items td:first-child { padding-left: 14px; }
	.items th:last-child, .items td:last-child { padding-right: 12px; }
	.name { all: unset; display: inline-block; vertical-align: bottom; max-width: 100%; box-sizing: border-box; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; cursor: pointer; font-weight: 600; color: var(--fg); text-transform: capitalize; border-radius: var(--r-sm); }
	.name:focus-visible { outline: 2px solid var(--focus); outline-offset: -2px; }
	.cat { margin-left: 8px; font-size: 12px; }
	.strong { color: var(--fg); font-weight: 600; }
	.cell { display: flex; align-items: baseline; gap: 6px; max-width: 220px; white-space: nowrap; }
	.cell .shop { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
	.cell > :not(.shop) { flex: none; }
	.chg { display: inline-flex; align-items: center; justify-content: flex-end; gap: 8px; }
	.c-x { width: 20px; }
	.chev { width: 16px; height: 16px; fill: none; stroke: var(--dim-2); stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; transition: transform var(--t-fast) var(--ease-out); vertical-align: middle; }
	.chev.open { transform: rotate(90deg); }
	.more button, .oncerow button { display: inline-flex; align-items: center; gap: 6px; min-height: 44px; font-weight: 600; font-size: 13px; color: var(--dim-1); }
	@container (max-width: 1000px) { .cat, .c-chg :global(.spark) { display: none; } }
	@container (max-width: 860px) { .c-cheap { display: none; } }
	@container (max-width: 640px) { .c-buys, .c-spent { display: none; } }

	.delta { color: var(--dim-2); font-size: 12px; }
	.delta.up { color: var(--debit); }
	.delta.down { color: var(--credit); }
	.range { display: inline-flex; align-items: center; gap: 8px; }
	.track { position: relative; display: inline-block; width: 48px; height: 6px; border-radius: 3px; background: var(--track); }
	.tick { position: absolute; top: -2px; width: 3px; height: 10px; margin-left: -1.5px; border-radius: 2px; background: var(--dim-1); }
	.tick.lo { background: var(--credit); }
	.tick.hi { background: var(--debit); }
	.rtext { font-size: 12px; color: var(--dim-2); }
	.spark { display: inline-block; vertical-align: middle; overflow: visible; }
	.spark path { fill: none; stroke: var(--dim-2); stroke-width: 1.5; stroke-linejoin: round; stroke-linecap: round; }
	.spark circle { fill: var(--accent); }
	.none { color: var(--dim-3); }
	.tag { display: inline-block; font-size: 11px; font-weight: 700; padding: 1px 7px; border-radius: var(--r-sm); line-height: 1.5; }
	.tag.good { background: color-mix(in srgb, var(--credit) 16%, transparent); }

	/* An open item: as many panes beside each other as have room. A pane never covers the next one. */
	.items tr.exp > td { height: auto; padding: 0; white-space: normal; background: var(--bg); }
	.bd { display: grid; gap: 16px 28px; padding: 14px; grid-template-columns: repeat(auto-fit, minmax(min(100%, 400px), 1fr)); }
	.bd > section { min-width: 0; }
	.tw { overflow-x: auto; }
	.tw table { width: 100%; }
	.bd h3 { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px; margin: 2px 0 6px; font-size: 13px; font-weight: 700; color: var(--dim-1); }
	.bd h3 .sub { font-weight: 400; font-size: 12px; }
	.mini td, .mini th { white-space: nowrap; }
	.mini td { height: 32px; font-size: 12px; }
	.mini td:nth-child(2):not(.r), .mini td:first-child:not(.sub) { max-width: 170px; overflow: hidden; text-overflow: ellipsis; }
	.hint { margin: 8px 0 0; font-size: 12px; }
	.bill { color: var(--accent-text); font-weight: 600; font-size: 12px; min-height: 28px; }
	.bill:hover { text-decoration: underline; text-underline-offset: 3px; }
	.trend { width: 100%; max-width: 460px; height: auto; display: block; }
	.trend .line { fill: none; stroke: var(--accent); stroke-width: 2; stroke-linejoin: round; stroke-linecap: round; }
	.trend .area { display: none; }
	.trend circle { fill: var(--accent); stroke: var(--bg); stroke-width: 1.5; }
	.axis, .hl { display: flex; justify-content: space-between; max-width: 460px; margin: 4px 0 0; font-size: 12px; }
	.hl { justify-content: flex-start; gap: 16px; }
	.hl b { color: var(--fg); }
	.settings { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 14px; }
	.joined { list-style: none; margin: 8px 0 0; padding: 0; font-size: 13px; color: var(--dim-1); }
	.joined li { display: flex; align-items: center; justify-content: space-between; gap: 8px; max-width: 460px; }

	.found { list-style: none; margin: 8px 0 0; padding: 0; }
	.found button { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; width: 100%; min-height: 44px; padding: 8px 10px; border-radius: var(--r-md); text-align: left; font-size: 14px; }
	.found button:hover { background: var(--fill-hover); }
	.found .sub { flex: none; font-size: 12px; }

	/* Phone and tablet: two lines for each item, and the item as its own page. */
	.cards { list-style: none; padding: 0; margin: 0; }
	.cards li + li { border-top: 1px solid var(--sep); }
	.item { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 2px 12px; width: 100%; min-height: 60px; padding: 10px 0; text-align: left; align-content: center; }
	.iname { font-weight: 600; text-transform: capitalize; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.iprice { font-weight: 600; white-space: nowrap; text-align: right; }
	.isub { min-width: 0; color: var(--dim-2); font-size: 12px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.isub.good { color: var(--credit); }
	.end { text-align: right; }
	.phonedetail { padding: 14px; }
	.phonedetail .bd { grid-template-columns: minmax(0, 1fr); padding: 12px 0 0; }
	.dhead { display: flex; justify-content: space-between; align-items: flex-start; gap: 8px; }
	.dhead h2 { margin: 0; font-size: var(--fs-subtitle); text-transform: capitalize; }
	.headline { display: flex; flex-wrap: wrap; align-items: baseline; gap: 6px 10px; margin: 12px 0; }
	.big { font-size: 20px; font-weight: 700; }
	.facts { display: flex; flex-wrap: wrap; gap: 8px 24px; margin: 0; }
	.facts dt { font-size: 12px; color: var(--dim-2); }
	.facts dd { margin: 0; font-weight: 600; }

	@media (max-width: 899px) {
		.filters { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); }
		.search { grid-column: 1 / -1; max-width: none; }
		.search input, .sel { height: 44px; max-width: none; width: 100%; }
		.search input { font-size: 16px; }
		.bill { min-width: 44px; min-height: 40px; }
	}
</style>
