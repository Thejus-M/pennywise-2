<script lang="ts">
	// A page that does not exist, or one that broke. The rail and the tab bar stay.
	import { page } from '$app/state';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import { report } from '#lib/fault.ts';
	const missing = $derived(page.status === 404);
	$effect(() => {
		if (!missing) report(`error page: ${page.error?.message ?? 'no message'}`);
	});
</script>

<svelte:head><title>{missing ? 'Not found' : 'Error'} · pennywise</title></svelte:head>
<main class="pw-page read">
	<EmptyState error title={missing ? 'This page does not exist' : 'Something broke on this page'} text={missing ? 'The address is wrong, or what was here is gone.' : 'Your data is safe. Reload the page. If it breaks again, open another page.'}>
		{#if !missing}<Button kind="main" onclick={() => location.reload()}>Reload</Button>{/if}
		<Button href="/">Go to Home</Button>
		{#if !missing && page.error?.message}<p class="why">{page.error.message}</p>{/if}
	</EmptyState>
</main>

<style>
	.why { flex-basis: 100%; margin: 8px 0 0; color: var(--dim-2); font-size: 12px; overflow-wrap: anywhere; }
</style>
