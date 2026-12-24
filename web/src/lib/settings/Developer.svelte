<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import { store } from '#lib/store.svelte.ts';
	import { setDeveloper } from './developer.ts';
</script>

<section class="card">
	<p class="help">Personal features for the owner's own setup. They stay hidden for everyone else.</p>
	<Switch label="Cashew sync" hint="The screens come later. On keeps the Cashew fields in the data." checked={!!store.modules.cashew} onchange={(v) => setDeveloper(true, { cashew: v })} />
	<span><Button onclick={() => setDeveloper(false)}>Turn off developer mode</Button></span>
</section>
