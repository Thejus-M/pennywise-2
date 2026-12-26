<script lang="ts">
	// Phone Home: every card bill, with the two sums on top: to pay now, and in the next bills so far.
	import { store, M } from '#lib/store.svelte.ts';
	import Limits from '#lib/bills/Limits.svelte';
	import BillRow from '#lib/bills/BillRow.svelte';

	const r = (n: number) => '₹' + M.formatGrouped(n);
</script>

{#if store.cardList.length > 0}
	<section class="card" aria-labelledby="pb-title">
		<div class="top">
			<div>
				<h2 id="pb-title">Bills · <span class="num" class:debit={store.billsDue > 0}>{store.billsUnknown ? '–' : r(store.billsDue)}</span> to pay</h2>
				{#if !store.billsUnknown && store.billsNext >= 0.005}<p><span class="num">{r(store.billsNext)}</span> in the next bills so far</p>{/if}
			</div>
			<a class="hit" href="/bills">Details</a>
		</div>
		<ul>{#each store.cardList as c (c.accountId)}<BillRow card={c} link />{/each}</ul>
		<div class="lim"><Limits brief /></div>
	</section>
{/if}

<style>
	.lim { padding: 0 12px; border-top: 1px solid var(--sep); }
	.card { padding: 14px 6px 8px; border-radius: var(--radius-card); }
	.top { display: flex; align-items: flex-start; justify-content: space-between; gap: 12px; padding: 0 10px 6px; }
	h2 { margin: 0; font-size: 15px; font-weight: 700; line-height: 22px; }
	p { margin: 2px 0 0; color: var(--dim-1); font-size: 13px; line-height: 18px; }
	p .num { color: var(--pending); font-weight: 700; }
	.hit { flex: none; color: var(--accent-text); font-size: 13px; font-weight: 600; line-height: 22px; text-decoration: none; }
	ul { list-style: none; margin: 0; padding: 0; }
</style>
