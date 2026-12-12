<!-- An account as the widget shows it on a payment: the card network's mark,
     the bank's mark, then the name in a small pill ("ICICI Pay ••4002"). -->
<script lang="ts">
	import BankMark, { bankOf } from './BankMark.svelte';
	import { ledger } from './ledger.svelte.ts';
	import NetworkMark from './NetworkMark.svelte';

	let { id, pill = true }: { id: string; pill?: boolean } = $props();
	const a = $derived(ledger.accounts.find((x) => x.id === id));
	// A card reads "SBI SimplyCLICK ••7001": the bank, the card's name, the last 4.
	const cardName = $derived.by(() => {
		if (!a || a.kind !== 'credit_card' || !a.institution) return '';
		const n = a.name.trim();
		const inst = a.institution.trim();
		// The account's own name often ends in the last 4 already ("SBI card ••7001").
		const bare = n.replace(/\s*(?:[•·*x.]+\s*)?\d{4}\s*$/i, '').trim();
		return bare.toLowerCase().startsWith(inst.toLowerCase()) ? bare.slice(inst.length).trim() : bare;
	});
	const label = $derived(
		a ? (a.last4 ? [a.institution ?? a.name, cardName, `••${a.last4}`].filter(Boolean).join(' ') : a.name) : ''
	);
</script>

{#if a}
	<span class="acct">
		<NetworkMark network={a.network} size={11} />
		<BankMark bank={bankOf(a.institution, a.name)} size={13} />
		<span class:pill>{label}</span>
	</span>
{/if}

<style>
	.acct {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		min-width: 0;
		max-width: 100%;
	}
	.acct > span:last-child {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.pill {
		padding: 0 6px;
		border-radius: 4px;
		background: color-mix(in srgb, var(--fg) 10%, transparent);
	}
</style>
