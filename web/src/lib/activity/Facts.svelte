<script lang="ts">
	// The changes of one payment, each in the one shape of facts.ts: icon, label, what it is now, amount.
	// All rows share their columns, so labels and amounts stand in line. A bill item has its name above its rows.
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { byItem, type Change } from './entries.ts';
	import { categoryOf, factsOf, isCategory } from './facts.ts';

	let { changes }: { changes: Change[] } = $props();
	const groups = $derived(byItem(changes).map((g) => ({ item: g.item, facts: factsOf(g.changes) })));
</script>

{#snippet cat(words: string)}
	{@const c = categoryOf(words)}<CatAvatar category={c.category} sub={c.sub} amount={-1} size={20} badge={false} />{c.sub || c.category}
{/snippet}

{#if groups.some((g) => g.facts.length)}
	<div class="facts">
		{#each groups as g (g.item)}
			{#if g.item}<p class="item">{g.item}</p>{/if}
			{#each g.facts as f (f.label)}
				{#each f.says as s, k (k)}
					<div class="fact" class:next={k > 0}>
						<span class="ic">{#if k === 0}<Icon name={f.icon} size={16} />{/if}</span>
						<span class="lab">{#if k === 0}{f.label}{:else}<span class="sr-only">{f.label}</span>{/if}</span>
						<span class="val">
							{#if s.was}<span class="was"><span class="sr-only">It was </span>{#if isCategory(s)}{@render cat(s.was)}{:else}{s.was}{/if}</span>{/if}
							{#if s.text}<span class="now" class:gone={s.gone}>{#if isCategory(s)}{@render cat(s.text)}{:else}{s.text}{/if}</span>{/if}
							{#if s.how}<small>{s.how}</small>{/if}
						</span>
						<span class="amt num">{s.amount ?? ''}</span>
					</div>
				{/each}
			{/each}
		{/each}
	</div>
{/if}

<style>
	.facts { display: grid; grid-template-columns: 18px 84px minmax(0, 1fr) auto; column-gap: 10px; padding: 4px 14px; border-radius: var(--r-md); background: var(--chip); }
	@media (max-width: 359px) { .facts { grid-template-columns: 16px 58px minmax(0, 1fr) auto; column-gap: 8px; padding: 2px 10px; } }
	.fact { display: grid; grid-template-columns: subgrid; grid-column: 1 / -1; align-items: baseline; padding: 10px 0; font-size: 14.5px; line-height: 21px; }
	.fact:not(:first-child):not(.next) { border-top: 1px solid var(--sep); }
	.next { padding-top: 0; }
	.item + .fact { border-top: 0; padding-top: 2px; }
	.ic { align-self: start; display: grid; place-items: center; height: 20px; color: var(--dim-2); }
	.lab { color: var(--dim-1); overflow-wrap: anywhere; }
	.val { display: grid; justify-items: start; gap: 2px; min-width: 0; }
	.was, .now { display: inline-flex; align-items: center; gap: 6px; min-width: 0; overflow-wrap: anywhere; }
	.now { color: var(--fg); font-weight: 550; }
	.was, .gone { color: var(--dim-2); text-decoration: line-through; text-decoration-thickness: 1px; }
	small { color: var(--dim-2); font-size: 12.5px; line-height: 16px; }
	.amt { font-weight: 650; white-space: nowrap; }
	.item { grid-column: 1 / -1; margin: 0; padding: 9px 0 0; border-top: 1px solid var(--sep); font-size: 13.5px; font-weight: 650; overflow-wrap: anywhere; }
	.item:first-child { border-top: 0; }
</style>
