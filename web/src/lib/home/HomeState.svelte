<script lang="ts">
	// Home and Insights with nothing to draw: the load failed, the server is away, or there is no payment
	// yet. One card with one action, never zeros and never placeholders that stay.
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import { store } from '#lib/store.svelte.ts';

	const ready = $derived(store.banks.filter((b: any) => b.configured && b.installed));
	const again = () => void store.refresh(true);
</script>

<section class="card">
	{#if !store.snap && store.offline}
		<EmptyState error title="Pennywise does not answer" text="Nothing is saved on this device yet. Check that the PC with Pennywise is on, then try again."><Button kind="main" busy={store.refreshing} onclick={again}>Try again</Button></EmptyState>
	{:else if !store.snap}
		<EmptyState error title="Your payments did not load" text={store.refreshError}><Button kind="main" busy={store.refreshing} onclick={again}>Try again</Button></EmptyState>
	{:else if ready.length}
		<EmptyState title="No payments yet" text="A fetch reads your payments from the bank. You type nothing."><Button kind="main" busy={store.anyFetching} disabled={store.offline} onclick={() => store.fetchAll()}>Fetch {ready.length > 1 ? 'all banks' : ready[0].label}</Button><Button href="/settings/banks">Add another bank</Button></EmptyState>
	{:else}
		<EmptyState title="Add your first bank" text="Pennywise reads your payments from the bank. You type nothing."><Button kind="main" href="/settings/banks">Add a bank</Button></EmptyState>
	{/if}
</section>

<style>
	.card { padding: 4px 20px; }
</style>
