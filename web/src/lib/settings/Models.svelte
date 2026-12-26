<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	import { store } from '#lib/store.svelte.ts';
	import SettingRow from './SettingRow.svelte';
	import LinkRow from './LinkRow.svelte';
	import ModelsNow from './ModelsNow.svelte';
	import TuneRows from './TuneRows.svelte';
	/** Payments whose category came from the AI and from nobody else. */
	const own = $derived(store.transactions.filter((t: any) => t.catSource === 'guess').map((t: any) => t.id as string)); // eslint-disable-line @typescript-eslint/no-explicit-any
	const asking = $derived(!!store.aiRun || Object.keys(store.aiAsking).length > 0);
</script>

<ModelsNow />
<TuneRows page="ai" />
{#if own.length && store.snap?.ai?.ready}
	<section class="card">
		<SettingRow id="again" name="Ask again" help="The AI chose the category of {own.length} {own.length === 1 ? 'payment' : 'payments'}. A category that you chose never changes.">
			<Button disabled={store.offline} busy={asking} onclick={() => void store.askAi(own)}>Ask again about {Math.min(own.length, 500)}</Button>
		</SettingRow>
	</section>
{/if}
<div class="card links"><LinkRow id="times" href="/settings/times" icon="clock" name="How long the AI takes" help="The time of each answer, and the usual time of each job" /></div>

<style>.links { padding: 4px; }</style>
