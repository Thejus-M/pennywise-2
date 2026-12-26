<script lang="ts">
	// A row that opens another page.
	import Icon, { type IconName } from '#lib/ui/Icon.svelte';
	import { press } from '#lib/motion.ts';
	let { href, icon, name, help = '', id = undefined }: { href: string; icon: IconName; name: string; help?: string; id?: string } = $props();
</script>

<a {href} {id} use:press><Icon name={icon} size={20} /><span><b>{name}</b>{#if help}<small>{help}</small>{/if}</span><Icon name="right" size={16} /></a>

<style>
	a { display: flex; align-items: center; gap: 14px; min-height: 60px; padding: 6px 12px; border-radius: var(--r-md); color: var(--fg); text-decoration: none; }
	span { flex: 1; min-width: 0; display: grid; }
	b { font-size: 15px; font-weight: 600; }
	small { color: var(--dim-2); font-size: 13px; }
	@media (hover: hover) { a:hover { background: var(--fill-hover); } }
</style>
