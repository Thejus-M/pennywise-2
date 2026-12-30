<script lang="ts">
	// Recurring payments on a page of their own: rent, SIPs, subscriptions, and the ended ones.
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import RecurringCard from '#lib/recurring/RecurringCard.svelte';
	import { store } from '#lib/store.svelte.ts';
</script>

<svelte:head><title>Recurring payments</title></svelte:head>
<main class="pw-page page" class:wide={store.wide}>
	<PageHeader title="Recurring payments" back="/bills" backLabel="Back to Bills" />
	<RecurringCard />
</main>
