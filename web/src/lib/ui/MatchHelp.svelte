<script lang="ts">
	// What the dots on a transfer mean. The line of the transfer that was tapped is marked.
	import { onDestroy } from 'svelte';
	import Sheet from './Sheet.svelte';
	import { HINT_DOTS, seen } from '#lib/tips.svelte.ts';
	let { on = 0, of = 3, onclose }: { on?: number; of?: 2 | 3; onclose: () => void } = $props();
	onDestroy(() => seen(HINT_DOTS));
	const LINES: { on: number; of: 2 | 3; head: string; text: string }[] = [
		{ on: 3, of: 3, head: 'Very sure', text: 'Both accounts show the same reference number, or you linked them.' },
		{ on: 2, of: 3, head: 'Fairly sure', text: 'The same amount, close days, and your own name on it.' },
		{ on: 1, of: 3, head: 'One side only', text: 'The other account is not fetched yet.' },
		{ on: 2, of: 2, head: 'Card bill', text: 'Two dots are the most here: a card does not show the reference number.' }
	];
</script>

<Sheet title="What the dots mean" sub="They say how sure Pennywise is that the two sides of a transfer belong together." size={420} {onclose}>
	<ul>
		{#each LINES as l (l.head)}
			{@const here = l.on === on && l.of === of}
			<li class:here>
				<span class="d" aria-hidden="true">{#each Array(l.of) as _, i (i)}<i class:on={i < l.on}></i>{/each}</span>
				<span class="t"><b>{l.head}{#if here}<em>this one</em>{/if}</b><span>{l.text}</span></span>
			</li>
		{/each}
	</ul>
	<p>A transfer never counts as spending. If a match is wrong, open the transfer and hold “not a transfer”.</p>
</Sheet>

<style>
	ul { display: grid; gap: 4px; margin: 0; padding: 0; list-style: none; }
	li { display: grid; grid-template-columns: 44px minmax(0, 1fr); gap: 10px; padding: 10px 12px; border-radius: var(--r-lg); }
	li.here { background: var(--accent-container); }
	.d { display: flex; gap: 5px; padding-top: 6px; }
	i { width: 9px; height: 9px; border-radius: 50%; background: var(--accent-text); opacity: 0.28; }
	i.on { opacity: 1; }
	.t { display: grid; gap: 1px; font-size: 14px; color: var(--dim-1); }
	b { font-size: 15px; color: var(--fg); }
	em { margin-left: 8px; font-size: 12px; font-style: normal; font-weight: 600; color: var(--accent-text); }
	p { margin: 14px 12px 4px; font-size: 13px; color: var(--dim-2); }
</style>
