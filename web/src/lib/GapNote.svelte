<!-- Says when the bank's balance and Pennywise disagree, and where to look. -->
<script lang="ts">
	import { dayLabel } from './dates.ts';
	import { ledger, type Account } from './ledger.svelte.ts';
	import { inr } from './money.ts';

	let { account }: { account: Account } = $props();
	const h = $derived(ledger.health.find((x) => x.account_id === account.id));
</script>

{#if account.gap_minor && account.reading_minor !== null && account.reading_on}
	<p class="note" role="status">
		{dayLabel(account.reading_on)}: the bank says {inr(account.reading_minor)}, but Pennywise has
		{inr(account.reading_minor + account.gap_minor)}. A payment is missing or counted twice. Fetch again, then
		check the lines around that day.
	</p>
{:else if h?.chain_break_on}
	<p class="note" role="status">
		{dayLabel(h.chain_break_on)}: the bank's running balance breaks here. A line may be missing. Fetch again
		to read it.
	</p>
{/if}

<style>
	.note {
		margin: var(--s-1) 0 0;
		padding: var(--s-2) var(--s-3);
		border-radius: var(--radius-sm);
		background: var(--danger-bg);
		color: var(--fg);
		font-size: var(--t-sm);
	}
</style>
