<script lang="ts">
	// Where this page is in the app: "Settings › More pages". Each step is a link. Nothing on a page of the menu.
	import { page } from '$app/state';
	import { wayTo } from '#lib/settings/index.ts';

	const steps = $derived(wayTo(page.url?.pathname ?? ''));
</script>

{#if steps.length}
	<nav class="way" aria-label="Where this page is">
		{#each steps as s, i (s.href)}{#if i}<span aria-hidden="true">›</span>{/if}<a href={s.href}>{s.name}</a>{/each}
	</nav>
{/if}

<style>
	.way { flex: 0 0 100%; display: flex; flex-wrap: wrap; align-items: center; gap: 0 6px; color: var(--dim-2); font-size: 13px; line-height: 20px; }
	a { position: relative; color: inherit; text-decoration: none; }
	@media (hover: hover) { a:hover { color: var(--accent-text); text-decoration: underline; text-underline-offset: 3px; } }
	@media (pointer: coarse) { a::after { content: ''; position: absolute; inset: -12px -4px; } }
</style>
