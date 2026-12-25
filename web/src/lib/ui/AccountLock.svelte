<script lang="ts">
	// Reconcile and lock (AN2): lock a savings account up to the day of the
	// bank's last balance, when the payments add up to it. A fetch then leaves those rows alone.
	import { store, M } from '#lib/store.svelte.ts';
	import Ask from './Ask.svelte';

	let { accountId }: { accountId: string } = $props();
	const through = $derived(store.locks[accountId] ?? '');
	const problems = $derived(store.balanceChecks[accountId]?.problems ?? 0);

	function lock() {
		store.write(['account-lock', accountId]);
		store.toast('Checking against the bank’s balance…');
	}
	function unlock() {
		store.write(['account-lock', accountId, '--unlock']);
	}
</script>

{#if through}
	<Ask text="Unlock this account? A fetch can then change or remove payments up to {M.formatDate(through)}." yes="Unlock" onyes={unlock}>{#snippet children(ask)}<button type="button" class="lock on" title="Rows up to {M.formatDate(through)} are locked. Click to unlock." onclick={ask}>
		<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 11h12v9H6z M8.5 11V8a3.5 3.5 0 0 1 7 0v3" /></svg>
		<span>locked to {M.formatDate(through)}</span>
	</button>{/snippet}</Ask>
{:else}
	<button type="button" class="lock" title={problems ? 'The payments do not add up to the bank’s balance yet, so this account cannot be locked' : 'Check the payments against the bank’s last balance, then lock them'} onclick={lock}>
		<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 11h12v9H6z M8.5 11V8a3.5 3.5 0 0 1 7 0" /></svg>
		<span>lock</span>
	</button>
{/if}

<style>
	.lock {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		min-height: 28px;
		padding: 0 8px;
		border-radius: var(--r-sm);
		font-size: 12px;
		font-weight: 600;
		color: var(--dim-2);
		background: none;
		border: 0;
		vertical-align: middle;
	}
	@media (hover: hover) { .lock:hover {
		background: var(--fill-hover);
	} }
	.lock.on {
		color: var(--accent-text);
	}
	svg {
		width: 14px;
		height: 14px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	@media (max-width: 899px) {
		.lock {
			min-height: 44px;
		}
	}
</style>
