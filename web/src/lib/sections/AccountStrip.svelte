<script lang="ts">
	// Accounts as a sideways strip of tiles: the bank mark (or the card network
	// mark) in a circle, and the last four digits. Alt+1..6 still toggle the first six.
	import { store } from '#lib/store.svelte.ts';
	import TileStrip from '#lib/ui/TileStrip.svelte';
	import FilterTile from '#lib/ui/FilterTile.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';

	const last4 = (a: any) => a.last4 ?? (String(a.label).match(/(\d{4})\s*$/) ?? ['', ''])[1];
</script>

<TileStrip label="Accounts">
	{#each store.accountOptions as a, i (a.key)}
		{@const on = store.filter.accounts.includes(a.key)}
		<FilterTile
			label={'··' + last4(a)}
			active={on}
			title={i < 6 ? `${a.label} (Alt+${i + 1})` : a.label}
			onclick={() => store.toggleAccount(a.key)}
			oncontextmenu={(e) => {
				e.preventDefault();
				if (on) store.toggleAccount(a.key);
			}}
		>
			{#snippet icon()}
				<span class="mark">
					{#if a.accountType !== 'checking' && a.network}<NetworkMark network={a.network} size={16} /><i class="of"><BankMark bank={a.bank} size={9} /></i>{:else}<BankMark bank={a.bank} size={16} />{/if}
				</span>
			{/snippet}
		</FilterTile>
	{/each}
</TileStrip>

<style>
	/* Whose card it is: the bank's logo in the corner. */
	.of { position: absolute; right: -3px; bottom: -3px; display: grid; place-items: center; width: 18px; height: 18px; border-radius: 50%; background: var(--surface); }
	.mark {
		position: relative;
		width: 34px;
		height: 34px;
		display: grid;
		place-items: center;
		background: var(--chip);
	}
</style>
