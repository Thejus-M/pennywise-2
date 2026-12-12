<script lang="ts">
	// Who got the most money this month.
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { topPayees, topSources } from '#lib/insights.ts';
	import { press, glide } from '#lib/motion.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';

	let { limit = 8 }: { limit?: number } = $props();
	let tab = $state<'out' | 'in'>('out');
	const nameOf = (t: any) => M.transactionDisplayName(t, store.merchantNames);
	const list = $derived(
		tab === 'out' ? topPayees(store.transactions, store.homeMonth, nameOf, limit) : topSources(store.transactions, store.homeMonth, nameOf, limit)
	);
	const max = $derived(Math.max(1, ...list.map((p) => p.amount)));
	const r = (n: number) => '₹' + M.formatGrouped(Math.round(n));
	// The card is one month (or one year), so the list is too (QA R2-15).
	function open(name: string) {
		store.clearFilters();
		const ym = store.homeMonth;
		if (ym.startsWith('FY-')) store.showFy(ym);
		else if (ym.startsWith('R:')) store.setPeriod(ym.slice(2, 12), ym.slice(13, 23));
		else if (ym) store.setFilterPart('month', ym);
		store.setFilterPart('dir', tab);
		store.setFilterPart('q', name);
		goto('/transactions');
	}
</script>

<section class="card" aria-labelledby="pay-title">
	<h2 class="card-title" id="pay-title">
		<span class="tabs" role="tablist" use:glide={{ active: 'button.on', bg: 'var(--fill-selected)', radius: '8px' }}>
			<button role="tab" aria-selected={tab === 'out'} class:on={tab === 'out'} use:press onclick={() => (tab = 'out')}>Top payees</button>
			<button role="tab" aria-selected={tab === 'in'} class:on={tab === 'in'} use:press onclick={() => (tab = 'in')}>Money in</button>
		</span><span class="sub">{store.homeMonth.startsWith('FY-') ? 'this year' : store.homeMonth.startsWith('R:') ? 'in this period' : 'this month'}</span></h2>
	{#if list.length === 0}
		<p class="empty">{tab === 'out' ? 'No payments' : 'No money in'} {store.homeMonth.startsWith('FY-') ? 'this year' : store.homeMonth.startsWith('R:') ? 'in this period' : 'this month'} yet.</p>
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
						<td class="r sub">{p.count}×</td>
						<td class="r num" class:credit={tab === 'in'}>{tab === 'in' ? '+' : ''}{r(p.amount)}</td>
					</tr>
				{/each}
			</tbody>
		</table>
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
