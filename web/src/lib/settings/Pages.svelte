<script lang="ts">
	// The pages that are used now and then.
	import Icon from '#lib/ui/Icon.svelte';
	import { press } from '#lib/motion.ts';
	import { PAGES } from './index.ts';
</script>

<ul class="card pages">
	{#each PAGES as p (p.href)}
		<li><a href={p.href} use:press><Icon name={p.icon} size={20} /><span><b>{p.name}</b><small>{p.help}</small></span><Icon name="right" size={16} /></a></li>
	{/each}
</ul>

<style>
	.pages { list-style: none; margin: 0; padding: 4px; display: grid; }
	li:not(:last-child) { border-bottom: 1px solid var(--sep); }
	a { display: flex; align-items: center; gap: 14px; min-height: 60px; padding: 6px 12px; border-radius: var(--r-md); color: var(--fg); text-decoration: none; }
	span { flex: 1; min-width: 0; display: grid; }
	b { font-size: 15px; font-weight: 600; }
	small { color: var(--dim-2); font-size: 13px; }
	@media (hover: hover) { a:hover { background: var(--fill-hover); } }
</style>
