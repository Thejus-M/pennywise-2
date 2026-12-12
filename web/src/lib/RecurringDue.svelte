<!-- Home: recurring payments not seen in the bank, and those due in 7 days. -->
<script lang="ts">
	import { api } from './api.ts';
	import { dayLabel, today } from './dates.ts';
	import { ledger } from './ledger.svelte.ts';
	import { inr } from './money.ts';
	import { app } from './session.svelte.ts';

	type S = { id: string; name: string; amount_minor: number; state: string; due_on: string | null; in_days: number | null };
	let list = $state<S[]>([]);
	type C = { account_id: string; name: string; statements: { id: string; left_minor: number; state: string; due_on: string; days_left: number }[] };
	let bills = $state<{ id: string; name: string; left: number; due: string; late: boolean }[]>([]);
	$effect(() => {
		void ledger.seq;
		if (app.locked) return;
		api<{ cards: C[] }>(`/views/cards?today=${today()}`, { quiet: true })
			.then((r) => {
				bills = r.cards
					.map((c) => ({ c, s: c.statements[0] }))
					.filter(({ s }) => s && (s.state === 'not_paid' || s.state === 'part_paid' || s.state === 'overdue') && s.days_left <= 10)
					.map(({ c, s }) => ({ id: s.id, name: c.name, left: s.left_minor, due: s.due_on, late: s.state === 'overdue' }));
			})
			.catch(() => (bills = []));
		api<{ series: S[] }>(`/views/recurring?today=${today()}`, { quiet: true })
			.then((r) => (list = r.series.filter((s) => s.state === 'late' || (s.state === 'due' && (s.in_days ?? 99) <= 7))))
			.catch(() => (list = []));
	});
</script>

{#if list.length || bills.length}
	<a class="card up" href={bills.length && !list.length ? '/cards' : '/recurring'}>
		<h2>Coming up</h2>
		<ul>
			{#each bills as b (b.id)}
				<li>
					<span class="nm">{b.name} bill<span class="small" class:late={b.late}>{b.late ? `Overdue since ${dayLabel(b.due)}` : `Pay by ${dayLabel(b.due)}`}</span></span>
					<span class="num">{inr(b.left)}</span>
				</li>
			{/each}
			{#each list.slice(0, 4) as s (s.id)}
				<li>
					<span class="nm">{s.name}<span class="small" class:late={s.state === 'late'}
							>{s.state === 'late' ? 'Not seen in the bank' : s.in_days === 0 ? 'Due today' : `Due ${dayLabel(s.due_on!)}`}</span
						></span
					>
					<span class="num">{inr(Math.abs(s.amount_minor))}</span>
				</li>
			{/each}
		</ul>
	</a>
{/if}

<style>
	.up {
		display: block;
		color: inherit;
		text-decoration: none;
	}
	h2 {
		margin: 0 0 var(--s-2);
		font-size: var(--t-base);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: var(--s-2);
	}
	li {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: var(--s-2);
	}
	.nm {
		display: grid;
		font-weight: 600;
	}
	.small {
		font-weight: 400;
		color: var(--accent-ink);
	}
	.small.late {
		color: var(--out);
		font-weight: 700;
	}
</style>
