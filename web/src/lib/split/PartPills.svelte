<script lang="ts">
	// Who had how much of one item, as pills: the smallest part is a circle, a part twice as big is twice
	// as wide. A tap says it in words; it never opens the value behind it.
	import { personInitials, splitColor } from './maths.ts';
	import { howMuch, inPill, pillWidths } from './pills.ts';
	import { buzz } from '#lib/motion.ts';
	import { M } from '#lib/store.svelte.ts';

	let { parts, order, qty = 1, active = null, words = false, small = false }: { parts: { name: string; amount: number }[]; order: string[]; qty?: number; active?: string | null; /** Name and amount of each one under the pills. */ words?: boolean; small?: boolean } = $props();
	const unit = $derived(small ? 20 : 24);
	const amounts = $derived(parts.map((p) => p.amount));
	/** The count or the percent stands in every pill that is bigger than the smallest one. */
	const said = $derived(amounts.map((a) => (a > Math.min(...amounts) * 1.1 ? inPill(a, amounts, qty) : '')));
	const wide = $derived(pillWidths(amounts, unit).map((w, i) => Math.max(w, said[i] ? unit * (said[i].length > 1 ? 2 : 1.6) : 0)));
	const total = $derived(parts.reduce((a, p) => a + p.amount, 0));
	let open = $state<string | null>(null);
	const told = $derived(words ? parts : parts.filter((p) => p.name === open));
	const rs = (n: number) => '₹' + M.formatGrouped(n);
</script>

<span class="parts" class:small style="--u: {unit}px">
	<span class="pills">
		{#each parts as p, i (p.name)}
			<button type="button" class:fade={active ? active !== p.name : !!open && open !== p.name} style="--c: {splitColor(p.name, order)}; width: {wide[i]}px" aria-expanded={words ? undefined : open === p.name}
				aria-label="{p.name}: {howMuch(p.amount, total, qty)}, {rs(p.amount)}" onclick={(e) => { e.stopPropagation(); open = open === p.name ? null : p.name; buzz('tap'); }}><span>{p.name === 'You' ? 'Y' : personInitials(p.name)}{#if said[i]}<i>{said[i]}</i>{/if}</span></button>
		{/each}
	</span>
	{#if told.length}
		<span class="told" role="status">
			{#each told as p (p.name)}<span style="--c: {splitColor(p.name, order)}"><b>{p.name}</b> {howMuch(p.amount, total, qty)} <b class="num">{rs(p.amount)}</b></span>{/each}
		</span>
	{/if}
</span>

<style>
	.parts { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 4px 10px; min-width: 0; }
	.pills { display: inline-flex; gap: 3px; }
	button {
		position: relative; flex: none; height: var(--u); padding: 0; display: grid; place-items: center; border: 0; border-radius: 999px; cursor: pointer;
		background: color-mix(in srgb, var(--c) 30%, var(--surface)); color: color-mix(in srgb, var(--c) 70%, var(--fg)); font-size: 10px; font-weight: 750; letter-spacing: -0.02em;
		transition: transform var(--t-fast) var(--ease-settle), opacity var(--t-fast) linear;
	}
	i { margin-left: 4px; font-style: normal; font-weight: 600; opacity: 0.85; }
	.small button { font-size: 8.5px; }
	/* A finger needs more room than the pill has. */
	button::after { content: ''; position: absolute; inset: -9px -1px; }
	button:active { transform: scale(0.92); }
	.fade { opacity: 0.35; }
	.told { display: grid; gap: 2px; font-size: 12.5px; line-height: 1.4; color: var(--dim-1); }
	.told > span::before { content: ''; display: inline-block; width: 7px; height: 7px; margin-right: 6px; border-radius: 50%; background: var(--c); }
	.told b { font-weight: 650; color: var(--fg); }
</style>
