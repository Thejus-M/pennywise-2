<script lang="ts">
	// Where a payment is from, the same way everywhere. This is the one standard for a credit card:
	// the network's logo, the bank in capitals, the last four digits. Where there is little room
	// (`tight`) the bank is a small logo in the corner of the network's, as in the filter: the two
	// logos never stand side by side. A bank account shows the logo of the bank.
	import BankMark from './BankMark.svelte';
	import NetworkMark from './NetworkMark.svelte';
	let { bank, last4 = '', network = '', card = !!network, tight = false, size = 10, text = '' }: {
		bank: string; last4?: string; network?: string;
		/** A credit card; its network may be unknown. */
		card?: boolean;
		tight?: boolean; size?: number;
		/** The full name of a bank account, where there is room. */
		text?: string;
	} = $props();
	const digits = $derived(last4 ? `••${last4}` : '');
	const words = $derived(card ? [tight && network ? '' : String(bank || '').toUpperCase(), digits || 'card'].filter(Boolean).join(' ') : text || digits || bank);
</script>

<span class="am">{#if network && tight && bank}<span class="two"><NetworkMark {network} {size} /><i><BankMark {bank} size={size * 0.58} /></i></span><span class="gone">{bank}</span>{:else if network}<NetworkMark {network} {size} />{:else if bank}<BankMark {bank} {size} />{/if}<span class="w">{words}</span></span>

<style>
	.am { display: inline-flex; align-items: center; gap: 5px; min-width: 0; vertical-align: middle; white-space: nowrap; }
	.two { position: relative; display: grid; place-items: center; flex: none; margin: 0 7px 7px 0; }
	.two i { position: absolute; right: -9px; bottom: -10px; display: grid; place-items: center; padding: 1.5px; border-radius: 50%; background: var(--surface); }
	.w { min-width: 0; overflow: hidden; text-overflow: ellipsis; }
	.gone { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
</style>
