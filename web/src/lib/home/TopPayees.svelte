<script lang="ts">
	import Segment from '#lib/ui/Segment.svelte';
	// Who got the most money this month.
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { topPayees, topSources, inPeriod, periodWords } from '#lib/insights.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';

	let { limit = 8 }: { limit?: number } = $props();
	const words = $derived(periodWords(store.homeMonth, store.today));
	let tab = $state<'out' | 'in'>('out');
	const nameOf = (t: any) => M.transactionDisplayName(t, store.merchantNames);
	const list = $derived(
		tab === 'out' ? topPayees(store.transactions, store.homeMonth, nameOf, limit) : topSources(store.transactions, store.homeMonth, nameOf, limit)
	);
	const max = $derived(Math.max(1, ...list.map((p) => p.amount)));
	const r = (n: number) => '₹' + M.formatGrouped(n);
	// The card is one month (or one year), so the list is too (QA R2-15).
	function open(name = '') {
		store.clearFilters();
		const ym = store.homeMonth;
		if (ym.startsWith('FY-')) store.showFy(ym);
		else if (ym.startsWith('R:')) store.setPeriod(ym.slice(2, 12), ym.slice(13, 23));
		else if (ym) store.setFilterPart('month', ym);
		store.setFilterPart('dir', tab);
		if (name) store.setFilterPart('q', name);
		goto('/transactions');
	}
</script>

<section class="card" aria-labelledby="pay-title">
	<h2 class="card-title" id="pay-title">
		<Segment title tabs label="Payees or money in" value={tab} onpick={(v) => (tab = v)} options={[{ id: 'out', label: 'Top payees' }, { id: 'in', label: 'Money in' }]} /><span class="sub">{words}</span></h2>
	{#if list.length === 0}
		<p class="empty">{tab === 'out' ? 'No payments' : 'No money in'} {words}{inPeriod(store.today, store.homeMonth) ? ' yet' : ''}.</p>
	{:else}
		<table class="tbl">
			<thead><tr><th>Payee</th><th class="r">Times</th><th class="r">Total</th></tr></thead>
			<tbody>
				{#each list as p, i (p.key)}
					<tr class="click" onclick={() => open(p.name)}>
						<td class="grow">
							<span class="who"><CatAvatar category={p.category} amount={tab === 'in' ? 1 : -1} size={20} /><span class="name">{p.name}</span></span>
							<span class="bar-cell thin"><span style="--i: {i}; width: {(p.amount / max) * 100}%; background: {tab === 'in' ? 'var(--credit)' : 'var(--accent)'}"></span></span>
						</td>
						<td class="r sub"><span role="img" aria-label="{p.count} payment{p.count === 1 ? '' : 's'}">{p.count}×</span></td>
						<td class="r num" class:credit={tab === 'in'}>{tab === 'in' ? '+' : ''}{r(p.amount)}</td>
					</tr>
				{/each}
			</tbody>
		</table>
		<button class="all" onclick={() => open()}>{tab === 'out' ? 'All payments' : 'All money in'} {words}</button>
	{/if}
</section>

<style>
	.who {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}
	.name {
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.all { width: 100%; min-height: 40px; margin-top: 4px; padding: 0; text-align: left; font-size: 13px; font-weight: 600; color: var(--accent-text); }
	@media (pointer: coarse) { .all { min-height: 44px; } }
	.thin {
		height: 3px;
		margin: 3px 0 0 28px;
	}
	.tbl td {
		height: 40px;
	}
	.sub {
		font-size: 12px;
		color: var(--dim-3);
		font-weight: 500;
	}
	.empty {
		margin: 0;
		font-size: 13px;
		color: var(--dim-2);
	}
</style>
