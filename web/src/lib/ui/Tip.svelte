<script lang="ts">
	// One tip while the user waits; the next one comes after some seconds.
	import { fade } from 'svelte/transition';
	import Icon from './Icon.svelte';
	import { reduced } from '#lib/motion.ts';
	import { tipAt } from '#lib/tips.svelte.ts';
	let now = $state(Date.now());
	$effect(() => {
		const t = setInterval(() => (now = Date.now()), 1000);
		return () => clearInterval(t);
	});
	const tip = $derived(tipAt(now));
</script>

<p class="tip"><Icon name="sparkle" size={14} />{#key tip}<span in:fade={{ duration: reduced() ? 0 : 200 }}><b>Tip</b> {tip}</span>{/key}</p>

<style>
	.tip { display: grid; grid-template-columns: 14px minmax(0, 1fr); gap: 8px; align-items: start; min-height: 3em; margin: 0; padding: 8px 14px 10px; font-size: 13px; line-height: 1.4; color: var(--dim-1); }
	.tip :global(svg) { margin-top: 2px; color: var(--accent-text); }
	b { margin-right: 4px; color: var(--accent-text); }
</style>
