<script lang="ts">
	// Before a module sends something out for the first time: what goes, to whom, and the user's yes or no.
	import Sheet from '#lib/ui/Sheet.svelte';
	import Button from '#lib/ui/Button.svelte';
	import { net } from './tune.svelte.ts';
	const ask = $derived(net.ask);
</script>

{#if ask}
	<Sheet title="Turn on {ask.one.name.toLowerCase()}?" sub="This needs the internet" size={460} onclose={() => ask.done(null)}>
		<p><b>What leaves this PC.</b> {ask.one.help}</p>
		<p>Nothing else goes out. You can turn it off again in Settings, Internet.</p>
		{#snippet foot()}<Button onclick={() => ask.done(false)}>Keep it off</Button><Button kind="main" onclick={() => ask.done(true)}>Turn on</Button>{/snippet}
	</Sheet>
{/if}

<style>
	p { margin: 0 0 10px; font-size: 14px; line-height: 1.5; color: var(--dim-1); }
	b { color: var(--fg); }
</style>
