<script lang="ts">
	import Icon from '#lib/ui/Icon.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	// Where the month's money went, by category, against the usual month
	// (median of the 3 months before). Click a row to see its transactions.
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { categoryChanges, categorySpend, against, categoryUsual, inPeriod, periodWords, tripsInPeriod } from '#lib/insights.ts';
	import { press } from '#lib/motion.ts';
	import Button from '#lib/ui/Button.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';

	let { limit = 9 }: { limit?: number } = $props();
	const list = $derived(categorySpend(store.transactions, store.homeMonth));
	const base = $derived(categoryUsual(store.transactions, store.homeMonth, store.today));
	const usual = $derived(base.by);
	const words = $derived(periodWords(store.homeMonth, store.today));
	const runs = $derived(inPeriod(store.today, store.homeMonth));
	let all = $state(false);
	const top = $derived(all ? list : list.slice(0, limit));
	let tab = $state<'share' | 'changed'>('share');
	const changes = $derived(categoryChanges(list, usual).slice(0, limit));
	const more = $derived(list.slice(limit));
	const most = $derived(Math.max(1, list[0]?.amount ?? 1));
	const touch = 'Open the payments of';
	const colorOf = (name: string) => store.categories.find((c: any) => c.name === name)?.color || 'var(--dim-4)';
	// trips in this period: one line each, apart from everyday categories
	const trips = $derived(tripsInPeriod(store.transactions, store.snap?.trips ?? [], store.homeMonth));
	const r = (n: number) => '₹' + M.formatGrouped(n);
	function open(name: string) {
		store.showCategory(name, store.homeMonth);
		goto('/transactions');
	}
</script>

<section class="card" aria-labelledby="cat-title">
	<h2 class="card-title" id="cat-title">
		<Segment title tabs label="Categories or what changed" value={tab} onpick={(v) => (tab = v)} options={[{ id: 'share', label: 'Categories' }, { id: 'changed', label: 'Changed' }]} />
		<span class="sub">{base.periods ? `vs usual${runs ? `, to ${M.formatDate(store.today)}` : ''}` : 'no earlier spending to compare'}</span>
	</h2>
	{#if tab === 'changed'}
		{#if !base.periods}
			<p class="empty">No earlier spending to compare with yet.</p>
		{:else if changes.length === 0}
			<p class="empty">Nothing moved from the usual.</p>
		{:else}
			<table class="tbl">
				<thead><tr><th>Category</th><th class="r">Now</th><th class="r">Usual</th><th class="r">Change</th></tr></thead>
				<tbody>
					{#each changes as c (c.name)}
						<tr class="click" onclick={() => open(c.name)}>
							<td class="grow"><span class="cat"><CatAvatar category={c.name === 'Uncategorized' ? '' : c.name} amount={-1} size={20} /><button class="nm" aria-label="{touch} {c.name}" onclick={(e) => { e.stopPropagation(); open(c.name); }}>{c.name}</button></span></td>
							<td class="r num">{r(c.amount)}</td>
							<td class="r num sub low"><span class="only">usual&nbsp;</span>{r(c.usual)}</td>
							<td class="r num chg" class:debit={c.change > 0} class:credit={c.change < 0}><Icon name={c.change > 0 ? 'up' : 'down'} size={13} /> {c.change > 0 ? '+' : '-'}{r(Math.abs(c.change))}</td>
						</tr>
					{/each}
				</tbody>
			</table>
		{/if}
	{:else if list.length === 0}
		<p class="empty">No spending {words}{runs ? ' yet' : ''}.</p>
	{:else}
		<div class="stack" aria-hidden="true">
			{#each list as c (c.name)}<span style="flex: {c.share}; background: {colorOf(c.name)}"></span>{/each}
		</div>
		<table class="tbl one">
			<thead><tr><th>Category</th><th class="r">Spent</th>{#if base.periods}<th class="r">vs usual</th>{/if}<th class="r">Share</th></tr></thead>
			<tbody>
				{#each top as c, i (c.name)}
					{@const u = usual.get(c.name) ?? 0}
					{@const how = against(c.amount, u)}
					<tr class="click" onclick={() => open(c.name)}>
						<td class="grow"><span class="cat"><CatAvatar category={c.name === 'Uncategorized' ? '' : c.name} amount={-1} size={20} /><button class="nm" aria-label="{touch} {c.name}" onclick={(e) => { e.stopPropagation(); open(c.name); }}>{c.name}</button></span></td>
						<td class="r num">{r(c.amount)}</td>
						{#if base.periods}<td class="r chg">
							{#if !base.seen.has(c.name)}<span class="sub">new</span>
							{:else if u <= 0}<span class="sub" title="Nothing by this day in the months before">no usual</span>
							{:else if how === 'same'}<span class="sub">as usual</span>
							{:else}<span class="num" class:debit={how === 'more'} class:credit={how === 'less'} title="{Math.round((Math.abs(c.amount - u) / u) * 100)}% {how} than {r(u)}"><Icon name={how === 'more' ? 'up' : 'down'} size={13} /><span class="amt">{r(Math.abs(c.amount - u))}</span><span class="pct">{Math.min(999, Math.round((Math.abs(c.amount - u) / u) * 100))}%</span><span class="vh"> {how} than usual</span></span>{/if}
						</td>{/if}
						<td class="r low"><span class="share"><span class="bar-cell"><span style="--i: {i}; width: {Math.max(3, (c.amount / most) * 100)}%; background: {colorOf(c.name)}"></span></span>{Math.round(c.share * 100)}%<span class="only">&nbsp;of all</span></span></td>
					</tr>
				{/each}
			</tbody>
		</table>
		{#if more.length}<Button kind="quiet" small onclick={() => (all = !all)}>{all ? 'Show less' : `${more.length} more · ${r(more.reduce((a, x) => a + x.amount, 0))}`}</Button>{/if}
	{/if}
	{#if trips.length && tab === 'share'}
		<div class="trips">
			{#each trips as t (t.id)}
				<a class="trip" href="/trips/{t.id}" use:press>
					<span class="nm"><Icon name="plane" size={14} /> <span class="to">Trip to {t.name}</span></span>
					<span class="sub">{t.count} {t.count === 1 ? 'payment' : 'payments'}{t.amount !== t.total ? ' · ' + r(t.total) + ' whole trip' : ''}</span>
					<span class="num">{r(t.amount)}</span>
				</a>
			{/each}
		</div>
	{/if}
</section>

<style>
	.trips {
		display: grid;
		gap: 4px;
		margin-top: 10px;
		padding-top: 10px;
		border-top: 1px dashed var(--sep);
	}
	.trip {
		display: grid;
		grid-template-columns: 1fr auto auto;
		gap: 12px;
		align-items: baseline;
		padding: 6px 8px;
		border-radius: var(--r-sm);
		color: inherit;
		text-decoration: none;
	}
	@media (hover: hover) { .trip:hover {
		background: var(--fill-hover);
	} }
	.trip .sub {
		color: var(--dim-2);
		font-size: 12px;
	}
	.cat {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}
	/* A long name ends in "…", not cut mid-letter (QA R1-10). */
	/* The whole row takes the touch: the name does not push its two lines apart. */
	@media (pointer: coarse) { tbody tr { min-height: 52px; } .trip { min-height: 44px; } }
	button.nm { padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; white-space: nowrap; cursor: pointer; }
	.only { display: none; }
	@media (max-width: 899px) { .only { display: inline; } }
	.stack { display: flex; gap: 2px; height: 8px; margin: 2px 0 8px; border-radius: var(--r-xs); overflow: hidden; }
	.pct { display: none; }
	.vh { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
	.trip { font-size: 13px; }
	.nm {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.chg :global(svg) { display: inline-block; vertical-align: -2px; margin-right: 2px; }
	.trip .nm { display: flex; align-items: center; gap: 6px; }
	.trip .nm :global(svg) { flex: none; }
	.to { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	/* Phone: two lines for each row, so the name is never cut to a letter. */
	@media (max-width: 899px) {
		thead { position: absolute; clip-path: inset(50%); }
		tbody tr { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; padding: 6px 0; border-bottom: 1px solid var(--sep); }
		tbody tr:last-child { border-bottom: 0; }
		tbody td { width: auto; height: auto; padding: 2px 0; border: 0; }
		tbody td.grow { max-width: none; }
		tbody td.low { order: 3; justify-self: start; padding-left: 28px; font-size: 12px; }
		tbody td.chg { order: 4; }
		/* The categories: one line each, the name, what moved and the amount, over a bar in the category's colour. */
		.one tbody tr { position: relative; grid-template-columns: minmax(0, 1fr) auto auto; column-gap: 10px; min-height: 44px; padding: 4px 0 6px; border-bottom: 0; }
		.one tbody td.chg { order: 1; }
		.one tbody td.chg .sub { display: none; }
		.one tbody td.num { order: 2; min-width: 88px; }
		.one tbody td.low { position: absolute; left: 28px; right: 0; bottom: 2px; padding: 0; justify-self: stretch; font-size: 0; line-height: 0; }
		.one .pct { display: inline; }
		.one .amt { display: none; }
		.one .share { display: block; font-size: 0; }
		.one .share .only { display: none; }
		.one .share .bar-cell { display: block; width: 100%; height: 3px; }
		.trip { grid-template-columns: minmax(0, 1fr) auto; row-gap: 2px; padding-inline: 0; }
		.trip .num { grid-column: 2; grid-row: 1; }
		.trip .sub { grid-column: 1 / -1; padding-left: 20px; }
	}
	.chg {
		font-size: 12px;
		font-weight: 600;
	}
	.share {
		display: inline-grid;
		grid-template-columns: 48px 32px;
		align-items: center;
		gap: 6px;
		font-size: 12px;
		color: var(--dim-2);
	}
	@media (max-width: 899px) {
		.share {
			display: inline;
		}
		.share .bar-cell {
			display: none;
		}
	}
	.sub {
		font-size: 12px;
		color: var(--dim-3);
		font-weight: 500;
	}
	.empty {
		margin: 6px 0 0;
		font-size: 12px;
		color: var(--dim-2);
	}
</style>
