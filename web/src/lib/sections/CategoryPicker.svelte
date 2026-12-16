<script lang="ts">
	import CatIcon from '#lib/ui/CatIcon.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	// The widget's ring-tile category picker: main step, then sub step.
	// Every category: the ones for the amount's sign first (money out: expense, money in: income), then the
	// others under "Other categories", so a credit can still be a Friend Settlement. Icons as on the rows.
	import { store, M } from '#lib/store.svelte.ts';
	import { popIn, rise, staggerDelay } from '#lib/motion.ts';

	let {
		amount,
		current = '',
		onpick
	}: { amount: number; current?: string; onpick: (cat: string, sub: string) => void } = $props();

	const kind = $derived(amount < 0 ? 'expense' : 'income');
	const own = (c: any) => c.type === kind || c.type === 'balance' || (c.type !== 'income' && c.type !== 'expense');
	const list = $derived(store.categories.filter(own));
	const others = $derived(store.categories.filter((c: any) => !own(c)));
	const icon = (c: any) => M.categoryIcon(c.name, store.categories);
	const subIcon = (c: any, s: string) => M.subcategoryIcon(c.name, s, store.categories) || icon(c);
	let main = $state<any>(null);
</script>

<div class="picker">
	{#if !main}
		{#snippet tiles(cs: any[])}
			<div class="grid four">
				{#each cs as c, i (c.name)}
					<button type="button" in:popIn={{ delay: staggerDelay(i, 14, 12), duration: 200, scale: 0.94 }} class="tile" class:current={c.name === current} title={c.name} onclick={() => (c.subcategories?.length ? (main = c) : onpick(c.name, ''))}>
						<span class="ring ico" style="--c: {c.color || 'var(--accent)'}"><CatIcon glyph={icon(c)} size={20} /></span>
						<span class="name cap">{c.name}</span>
					</button>
				{/each}
			</div>
		{/snippet}
		{@render tiles(list)}
		{#if others.length}
			<span class="more cap">Other categories</span>
			{@render tiles(others)}
		{/if}
	{:else}
		<div class="sub-head">
			<button class="link cap" onclick={() => (main = null)}><Icon name="left" size={14} /> Back</button>
			<button class="link cap" onclick={() => onpick(main.name, '')}>Just {main.name}</button>
		</div>
		<div class="grid three" in:rise={{ x: 14, y: 0, duration: 220 }}>
			{#each main.subcategories as s (s)}
				<button type="button" class="tile" title={s} onclick={() => onpick(main.name, s)}>
					<span class="ring ico" style="--c: {main.color || 'var(--accent)'}"><CatIcon glyph={subIcon(main, s)} size={20} /></span>
					<span class="name cap">{s}</span>
				</button>
			{/each}
		</div>
	{/if}
</div>

<style>
	.picker {
		display: grid;
		gap: calc(6 * var(--dp));
	}
	.grid {
		display: grid;
		gap: calc(4 * var(--dp));
	}
	.four {
		grid-template-columns: repeat(4, minmax(0, 1fr));
	}
	.three {
		grid-template-columns: repeat(3, minmax(0, 1fr));
	}
	.tile {
		display: grid;
		justify-items: center;
		gap: calc(3 * var(--dp));
		padding: calc(6 * var(--dp)) calc(2 * var(--dp));
		border-radius: var(--radius);
		transition: background-color 100ms var(--ease);
	}
	.tile:hover {
		background: var(--fill-hover);
	}
	.tile.current {
		background: var(--fill-selected);
	}
	.ring {
		width: calc(30 * var(--dp));
		height: calc(30 * var(--dp));
		border-radius: 50%;
		border: 1.5px solid color-mix(in srgb, var(--c) 85%, transparent);
		color: color-mix(in srgb, var(--c) 70%, var(--fg));
		display: grid;
		place-items: center;
		font-size: var(--fs-subtitle);
	}
	.name {
		text-align: center;
		line-height: 1.15;
		overflow-wrap: anywhere;
	}
	.more {
		color: var(--dim-2);
		font-weight: 700;
		margin-top: calc(4 * var(--dp));
	}
	.sub-head {
		display: flex;
		justify-content: space-between;
	}
	.link {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		color: var(--accent);
		font-weight: 700;
		padding: calc(3 * var(--dp)) calc(4 * var(--dp));
	}
</style>
