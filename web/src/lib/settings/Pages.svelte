<script lang="ts">
	// The pages that are used now and then.
	import LinkRow from './LinkRow.svelte';
	import { PAGES } from './index.ts';
</script>

<ul class="card pages">
	{#each PAGES as p (p.href)}<li><LinkRow href={p.href} icon={p.icon} name={p.name} help={p.help} /></li>{/each}
</ul>

<style>
	.pages { list-style: none; margin: 0; padding: 4px; display: grid; }
	li:not(:last-child) { border-bottom: 1px solid var(--sep); }
</style>
