<script lang="ts">
	// Where a payment is from, the same way everywhere (as in the widget): a card shows its network
	// and the name of the bank in words; a bank account shows the logo of the bank.
	import BankMark from './BankMark.svelte';
	import NetworkMark from './NetworkMark.svelte';
	let { bank, last4 = '', network = '', size = 10, text = '' }: { bank: string; last4?: string; network?: string; size?: number; /** The full name of the account, where there is room. */ text?: string } = $props();
	const words = $derived(text || (network && bank ? `${bank} ` : '') + (last4 ? `••${last4}` : ''));
</script>

<span class="am">{#if network}<NetworkMark {network} {size} />{:else}<BankMark {bank} {size} />{/if}<span class="w">{words || bank}</span></span>

<style>
	.am { display: inline-flex; align-items: center; gap: 5px; min-width: 0; vertical-align: middle; white-space: nowrap; }
	.w { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
</style>
