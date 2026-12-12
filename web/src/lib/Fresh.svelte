<!-- The freshness dot for an account a bank feeds (DESIGN.md §6). -->
<script lang="ts">
	import { freshness, ledger } from './ledger.svelte.ts';

	let { account, label = false }: { account: string; label?: boolean } = $props();
	const f = $derived((void ledger.health, void ledger.accounts, freshness(account)));
</script>

{#if f}
	<span class="fresh {f.level}" title={f.text}>
		<span class="dot" aria-hidden="true"></span>
		{#if label}<span>{f.text}</span>{:else}<span class="sr">{f.text}</span>{/if}
	</span>
{/if}

<style>
	.fresh {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: var(--t-sm);
		color: var(--muted);
	}
	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		flex: none;
		background: var(--in);
	}
	.stale .dot {
		background: var(--warn);
	}
	.gap .dot {
		background: var(--danger);
	}
	.gap {
		color: var(--danger);
	}
	.sr {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip-path: inset(50%);
		white-space: nowrap;
	}
</style>
