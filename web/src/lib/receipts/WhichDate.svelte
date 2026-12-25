<script lang="ts">
	// The bill says one day and its photo was made on another: both are shown, and the user says which one counts.
	import { store, M } from '#lib/store.svelte.ts';
	import Button from '#lib/ui/Button.svelte';
	let { receipt }: { receipt: any } = $props();
	const days = $derived(receipt.scanning ? null : receipt.days);
	const two = $derived([
		['printed', 'On the bill', days?.printed],
		['photo', days?.file ? 'Date of the file' : 'Photo taken', days?.photo]
	] as const);
</script>

{#if days}
	<div class="which" class:ask={!days.from} role="group" aria-label="Which date is right?">
		{#if !days.from}<b>Which date is right?</b>{/if}
		<div class="two">
			{#each two as [from, label, day] (from)}
				<Button small={!!days.from} kind={days.from ? 'quiet' : 'tonal'} disabled={store.offline} pressed={days.from ? receipt.date === day : undefined} onclick={() => store.pickDay(receipt.id, from)}><span class="d"><small>{label}</small><span class="num">{M.formatDate(day)}</span></span></Button>
			{/each}
		</div>
	</div>
{/if}

<style>
	.which { display: grid; gap: 8px; margin-bottom: 10px; }
	.ask { padding: 12px; border-radius: var(--r-md); background: color-mix(in srgb, var(--pending) 13%, var(--surface)); }
	b { font-size: 14px; }
	.two { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
	.two > :global(*) { width: 100%; height: auto; min-height: 44px; padding-block: 6px; }
	.d { display: grid; gap: 1px; justify-items: center; }
	small { color: var(--dim-1); font-size: 12px; font-weight: 500; }
</style>
