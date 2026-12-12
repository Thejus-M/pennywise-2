<script lang="ts">
	// Text with rupee amounts in it ("paid ₹588.82 · 06-Nov"): each amount
	// gets the .num class, so it uses the figure font and Hide amounts blurs
	// only the amounts, not the words around them.
	let { text }: { text: string } = $props();
	const parts = $derived(String(text ?? '').split(/([-+]?₹[\d,]+(?:\.\d+)?)/));
</script>

{#each parts as p, i (i)}{#if i % 2}<span class="num">{p}</span>{:else}{p}{/if}{/each}
