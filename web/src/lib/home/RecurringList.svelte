<script lang="ts">
	// Every recurring series from Cashew (dev mode): paid this cycle, not paid yet, or ended.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { store, M } from '#lib/store.svelte.ts';

	let showEnded = $state(false);
	const all = $derived<any[]>(store.snap?.recurring ?? []);
	const list = $derived<any[]>(M.recurringOrder(all, showEnded));
	const ended = $derived(all.filter((s: any) => !s.active || s.state === 'ended').length);
	const r = (n: number) => '₹' + M.formatGrouped(Math.round(Math.abs(Number(n) || 0)));
	const pill = (s: any) => (s.state === 'paid' ? ['Paid', 'credit'] : s.state === 'late' ? ['Not paid', 'debit'] : s.state === 'ended' || !s.active ? ['Ended', 'muted'] : ['Not paid', (Number(s.inDays) || 0) <= 3 ? 'pending' : 'muted']);
</script>

{#if all.length}
	<section class="card rec" id="recurring" aria-label="Recurring payments">
		<div class="head">
			<h2>Recurring{#if store.recurringLate}<span class="late">{store.recurringLate} overdue</span>{/if}</h2>
			{#if ended}<button class="link" onclick={() => (showEnded = !showEnded)}>{showEnded ? 'Hide ended' : `Ended (${ended})`}</button>{/if}
		</div>
		<ul>
			{#each list as s (s.title + s.account + s.next)}
				{@const [p, tone] = pill(s)}
				<li>
					<span class="nm">{s.title}<span class="sub">{M.recurringLine(s)}</span></span>
					<span class="amt">{r(s.amount)}</span>
					<span class="pill {tone}">{p}{#if s.state !== 'paid' && s.active && s.state !== 'ended'}<span class="when"> · {M.recurringStateText(s).text}</span>{/if}</span>
				</li>
			{/each}
		</ul>
	</section>
{/if}

<style>
	.rec { padding: 12px 16px 14px; }
	.head { display: flex; justify-content: space-between; align-items: center; min-height: 28px; }
	.late { margin-left: 8px; padding: 1px 8px; border-radius: var(--r-sm); background: var(--debit); color: var(--on-debit); font-size: 11px; }
	h2 { margin: 0; font-size: 13px; font-weight: 700; color: var(--dim-1); }
	.link { border: 0; background: none; color: var(--accent-text); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
	ul { list-style: none; margin: 4px 0 0; padding: 0; }
	li { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 2px 12px; align-items: center; padding: 8px 0; border-top: 1px solid var(--sep); }
	.nm { display: grid; min-width: 0; font-size: 13px; font-weight: 600; }
	.nm, .sub { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.sub { color: var(--dim-2); font-size: 12px; font-weight: 400; }
	.amt { font-family: var(--mono); font-weight: 700; font-size: 13px; text-align: right; }
	.pill { grid-column: 1 / -1; justify-self: start; padding: 1px 8px; border-radius: var(--r-sm); font-size: 11px; font-weight: 700; --c: var(--dim-2); color: var(--c); background: color-mix(in srgb, var(--c) 12%, transparent); }
	.pill.credit { --c: var(--credit); }
	.pill.debit { --c: var(--debit); }
	.pill.pending { --c: var(--pending); }
	.when { font-weight: 400; }
</style>
