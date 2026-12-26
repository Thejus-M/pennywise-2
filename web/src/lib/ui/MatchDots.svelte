<script lang="ts">
	// Three dots: how sure the two sides of a transfer belong together. A card bill has two, one for
	// each side: the bank payment, then the card. A tap says what the dots mean.
	import MatchHelp from './MatchHelp.svelte';
	let { lit, word = '' }: { /** Which dots are lit. Two of them: a card bill. */ lit: boolean[]; word?: string } = $props();
	let open = $state(false);
</script>

<button type="button" class="pips" aria-label="Match: {word}. What do the dots mean?" title="What do the dots mean?" onclick={(e) => { e.stopPropagation(); open = true; }} onkeydown={(e) => e.stopPropagation()}>
	{#each lit as on, i (i)}<i class:on></i>{/each}
</button>
{#if open}<MatchHelp {lit} onclose={() => (open = false)} />{/if}

<style>
	.pips { position: relative; display: inline-flex; gap: 3px; padding: 4px 0; border: 0; background: none; color: inherit; cursor: pointer; }
	/* A finger needs more room than the dots take. */
	.pips::after { content: ''; position: absolute; inset: -12px -10px -10px -24px; }
	i { width: 6px; height: 6px; border-radius: 50%; background: currentColor; opacity: 0.3; }
	i.on { opacity: 1; }
</style>
