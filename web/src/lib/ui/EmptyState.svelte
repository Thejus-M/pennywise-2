<script lang="ts">
	// Nothing here: what it is, one line that says what to do, one action. The same part says that a
	// load failed, so "empty" never shows when the truth is "it did not load".
	import type { Snippet } from 'svelte';
	let { title, text = '', error = false, children }: { title: string; text?: string; error?: boolean; children?: Snippet } = $props();
</script>

<div class="empty" role={error ? 'alert' : undefined}>
	<h2>{title}</h2>
	{#if text}<p>{text}</p>{/if}
	{#if children}<div class="do">{@render children()}</div>{/if}
</div>

<style>
	.empty { display: grid; justify-items: start; gap: 6px; padding: 28px 0; }
	h2 { margin: 0; font-size: var(--t-lg); font-weight: 700; }
	p { margin: 0; color: var(--dim-1); font-size: 14px; max-width: 56ch; }
	.do { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 8px; }
</style>
