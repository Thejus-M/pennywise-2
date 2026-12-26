<script lang="ts">
	// How sure the app is that the two sides of a transfer belong together. A tap says what the dots mean.
	import MatchHelp from './MatchHelp.svelte';
	let { on, of = 3, word = '' }: { on: number; /** A card bill has two at most: a card never shows the reference number. */ of?: 2 | 3; word?: string } = $props();
	let open = $state(false);
</script>

<button type="button" class="pips" aria-label="How sure is this match: {word}. What do the dots mean?" title="What do the dots mean?" onclick={(e) => { e.stopPropagation(); open = true; }} onkeydown={(e) => e.stopPropagation()}>
	{#each Array(of) as _, i (i)}<i class:on={i < on}></i>{/each}
</button>
{#if open}<MatchHelp {on} {of} onclose={() => (open = false)} />{/if}

<style>
	.pips { position: relative; display: inline-flex; gap: 3px; padding: 4px 0; border: 0; background: none; color: inherit; cursor: pointer; }
	/* A finger needs more room than the dots take. */
	.pips::after { content: ''; position: absolute; inset: -12px -10px -10px -24px; }
	i { width: 6px; height: 6px; border-radius: 50%; background: currentColor; opacity: 0.3; }
	i.on { opacity: 1; }
</style>
