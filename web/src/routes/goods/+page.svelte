<!-- Items from your bills and what each cost over time (the widget's goods):
     the price per kg, litre or piece, the cheapest shop, and every purchase. -->
<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import { app } from '#lib/session.svelte.ts';
	import { buzz } from '#lib/haptics.ts';
	import { ledger } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { dayLabel } from '#lib/dates.ts';

	type Price = { bill_id: string; date: string | null; shop: string | null; unit_minor: number; unit: string; qty: number | null; amount_minor: number | null; printed: string };
	type Good = { key: string; name: string; category: string | null; prices: Price[]; spent_minor: number };

	let goods = $state<Good[] | null>(null);
	let error = $state('');
	let q = $state('');
	let openKey = $state<string | null>(null);

	async function load() {
		try {
			goods = (await api<{ goods: Good[] }>('/views/goods')).goods;
		} catch (e) {
			error = message(e);
		}
	}
	$effect(() => {
		void ledger.seq;
		if (!app.locked) load();
	});

	const shown = $derived(
		(goods ?? []).filter((g) => !q.trim() || g.key.includes(q.trim().toLowerCase()) || (g.category ?? '').toLowerCase().includes(q.trim().toLowerCase()))
	);

	function last(g: Good) {
		return g.prices[g.prices.length - 1];
	}
	function low(g: Good) {
		return g.prices.reduce((a, p) => (p.unit_minor < a.unit_minor ? p : a), g.prices[0]);
	}
	function per(p: Price) {
		return p.unit === 'each' ? 'each' : `per ${p.unit}`;
	}
	/** Change of the last price against the one before, in %. */
	function trend(g: Good): number | null {
		if (g.prices.length < 2) return null;
		const a = g.prices[g.prices.length - 2].unit_minor, b = last(g).unit_minor;
		return a ? Math.round(((b - a) / a) * 100) : null;
	}
	function spark(g: Good): string {
		const v = g.prices.map((p) => p.unit_minor);
		const lo = Math.min(...v), hi = Math.max(...v), w = 64, h = 18;
		return v.map((x, i) => `${v.length === 1 ? w / 2 : (i / (v.length - 1)) * w},${hi === lo ? h / 2 : h - ((x - lo) / (hi - lo)) * h}`).join(' ');
	}
</script>

<svelte:head><title>Items · Pennywise</title></svelte:head>

<h1>Items</h1>
<p class="lead">What you bought on your bills, and what it cost each time.</p>
{#if error}<p class="err">{error}</p>{/if}
<input class="search" type="search" placeholder="Search items" bind:value={q} />
{#if goods === null}
	<p class="muted">Loading…</p>
{:else if !shown.length}
	<section class="card empty"><p>No items yet. Bills with items fill this list.</p></section>
{:else}
	<section class="card">
		<ul class="list">
			{#each shown as g (g.key)}
				{@const l = last(g)}
				{@const t = trend(g)}
				<li>
					<button class="row-btn" aria-expanded={openKey === g.key} onclick={() => ((openKey = openKey === g.key ? null : g.key), buzz('tap'))}>
						<span class="main">
							<span class="name">{g.name}</span>
							<span class="muted small">{g.prices.length} bought{g.category ? ` · ${g.category}` : ''} · {inr(g.spent_minor)} in all</span>
						</span>
						{#if g.prices.length > 1}
							<svg class="spark" viewBox="-2 -2 68 22" aria-hidden="true"><polyline points={spark(g)} /></svg>
						{/if}
						<span class="price">
							<span class="num">{inr(l.unit_minor)}</span>
							<span class="muted small">{per(l)}{#if t !== null && t !== 0}<span class:up={t > 0} class:down={t < 0}> {t > 0 ? '▲' : '▼'}{Math.abs(t)}%</span>{/if}</span>
						</span>
					</button>
					{#if openKey === g.key}
						{@const lo = low(g)}
						<p class="muted small best">Cheapest: {inr(lo.unit_minor)} {per(lo)}{lo.shop ? ` at ${lo.shop}` : ''}</p>
						<ul class="buys">
							{#each [...g.prices].reverse() as p, i (i)}
								<li>
									<span>{p.shop ?? 'Shop not read'}<span class="muted small"> · {p.date ? dayLabel(p.date) : 'no date'}{p.qty ? ` · ${p.qty}` : ''}</span></span>
									<span class="num">{inr(p.unit_minor)} <span class="muted small">{per(p)}</span></span>
								</li>
							{/each}
						</ul>
					{/if}
				</li>
			{/each}
		</ul>
	</section>
{/if}

<style>
	.search {
		width: 100%;
		margin: var(--s-3) 0;
	}
	.row-btn {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		width: 100%;
		text-align: left;
	}
	.main {
		display: grid;
		flex: 1;
		min-width: 0;
	}
	.name {
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.price {
		display: grid;
		justify-items: end;
		flex: none;
	}
	.spark {
		flex: none;
		width: 64px;
		height: 20px;
	}
	.spark polyline {
		fill: none;
		stroke: var(--muted);
		stroke-width: 1.5;
	}
	.up {
		color: var(--bad, #e57373);
	}
	.down {
		color: var(--good, #81c784);
	}
	.best {
		margin: var(--s-2) 0;
	}
	.buys {
		list-style: none;
		padding: 0;
		margin: 0 0 var(--s-3);
		display: grid;
		gap: 6px;
	}
	.buys li {
		display: flex;
		justify-content: space-between;
		gap: var(--s-3);
	}
</style>
