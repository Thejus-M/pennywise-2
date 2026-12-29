<script lang="ts">
	// "Why no rule?" in an open payment that has no category of its own: the user's rules that fit but for
	// one condition. Nothing shows when no rule is near.
	import { slide } from 'svelte/transition';
	import { quintOut, reduced } from '#lib/motion.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { p2 } from '#lib/p2/client.ts';
	import { whyText, type Near } from './rules.ts';

	let { t }: { t: any } = $props();
	let near = $state<Near[]>([]);
	let open = $state(false);
	// Asked again when the payment or what it says changes.
	const key = $derived(JSON.stringify([t.id, t.category, t.subcategory, t.note, t.ai?.reason]));
	$effect(() => {
		void key;
		const stop = new AbortController();
		p2<{ near?: Near[] }>(`/views/rules/why/${encodeURIComponent(t.id)}`, { signal: stop.signal })
			.then((r) => { if (!stop.signal.aborted) near = r.near ?? []; })
			.catch(() => {}); // only a help: without an answer it is not there
		return () => stop.abort();
	});
</script>

{#if near.length}
	<div class="whynot">
		<button type="button" aria-expanded={open} onclick={() => (open = !open)}>Why no rule? <Icon name={open ? 'up' : 'down'} size={14} /></button>
		{#if open}
			<ul transition:slide={{ duration: reduced() ? 0 : 180, easing: quintOut }}>
				{#each near as n (n.rule_id)}<li><b>{n.name}</b> {whyText(n.miss)}</li>{/each}
				<li><a href="/settings/rules">Open your rules</a></li>
			</ul>
		{/if}
	</div>
{/if}

<style>
	.whynot { min-width: 0; }
	button { display: inline-flex; align-items: center; gap: 6px; min-height: 44px; color: var(--dim-1); font-size: 13px; font-weight: 600; text-align: left; }
	ul { list-style: none; display: grid; gap: 6px; margin: 0; padding: 0 0 6px; color: var(--dim-1); font-size: 14px; line-height: 20px; }
	li { overflow-wrap: anywhere; }
	b { color: var(--fg); font-weight: 600; }
	a { display: inline-flex; align-items: center; min-height: 32px; color: var(--accent-text); font-size: 13px; font-weight: 600; }
</style>
