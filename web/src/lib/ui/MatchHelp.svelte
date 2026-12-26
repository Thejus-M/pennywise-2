<script lang="ts">
	// What the dots on a transfer mean. The line of the transfer that was tapped is marked.
	import { onDestroy } from 'svelte';
	import Sheet from './Sheet.svelte';
	import { HINT_DOTS, seen } from '#lib/tips.svelte.ts';
	let { lit = [], onclose }: { lit?: boolean[]; onclose: () => void } = $props();
	onDestroy(() => seen(HINT_DOTS));
	const key = $derived(lit.map(Number).join(''));
	const GROUPS = $derived([
		{
			head: 'Card bill: one dot for each side',
			lines: [
				{ dots: '11', head: 'Both are here', text: 'The bank payment and the payment on the card are both fetched.' },
				{ dots: '10', head: 'The card is not fetched yet', text: 'Only the bank payment is here. Fetch the card, and the second dot lights up.' },
				...(key === '01' ? [{ dots: '01', head: 'The bank is not fetched yet', text: 'Only the payment on the card is here.' }] : [])
			]
		},
		{
			head: 'Other transfers: how sure the match is',
			lines: [
				{ dots: '111', head: 'Very sure', text: 'Both accounts show the same reference number, or you linked them.' },
				{ dots: '110', head: 'Fairly sure', text: 'The same amount, close days, and your own name on it.' },
				{ dots: '100', head: 'One side only', text: 'The other account is not fetched yet.' }
			]
		}
	]);
</script>

<Sheet title="What the dots mean" size={420} {onclose}>
	{#each GROUPS as g (g.head)}
		<h3>{g.head}</h3>
		<ul>
			{#each g.lines as l (l.dots)}
				<li class:here={l.dots === key}>
					<span class="d" aria-hidden="true">{#each l.dots as d, i (i)}<i class:on={d === '1'}></i>{/each}</span>
					<span class="t"><b>{l.head}{#if l.dots === key}<em>this one</em>{/if}</b><span>{l.text}</span></span>
				</li>
			{/each}
		</ul>
	{/each}
	<p>A transfer never counts as spending. If a match is wrong, open the transfer and hold “not a transfer”.</p>
</Sheet>

<style>
	h3 { margin: 10px 12px 2px; font-size: 13px; font-weight: 600; color: var(--dim-2); }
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
