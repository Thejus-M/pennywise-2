<script lang="ts">
	// The row-state filters: one wrapping row of small dropdown buttons. The open
	// one shows its options in a row under the buttons (not a floating list), so
	// it never covers the other buttons. A picked option closes the row.
	import { store } from '#lib/store.svelte.ts';
	import { MORE_PARTS } from '#lib/more-filters.ts';
	import { press, glide, popIn } from '#lib/motion.ts';
	import { slide } from 'svelte/transition';
	import { quintOut } from '#lib/motion.ts';

	type Part = { part: string; title: string; hint?: string; options: { value: string; label: string }[] };

	let originX = $state(0);
	const f = $derived(store.filter);
	const cashew = $derived(store.developer && !!store.modules?.cashew);
	const parts: Part[] = $derived([
		{ part: 'dir', title: 'In / out', options: [{ value: 'out', label: 'Money out' }, { value: 'in', label: 'Money in' }] },
		{
			part: 'tracked',
			// with Cashew on, "tracked" is "in Cashew" (found by the sync)
			title: cashew ? 'Cashew' : 'Review',
			options: [
				{ value: 'untracked', label: cashew ? 'Not in Cashew yet' : 'To review' },
				{ value: 'tracked', label: cashew ? 'In Cashew' : 'Reviewed' },
				...(cashew ? [{ value: 'tosync', label: 'To sync' }] : [])
			]
		},
		{ part: 'transfers', title: 'Transfers', options: [{ value: 'only', label: 'Only transfers' }, { value: 'hide', label: 'No transfers' }] },
		{ part: 'pending', title: 'Status', options: [{ value: 'only', label: 'Pending' }, { value: 'hide', label: 'Settled' }] },
		...(Object.keys(store.linkedIds).length > 0 || (f.bill ?? 'any') !== 'any'
			? [{ part: 'bill', title: 'Bill', options: [{ value: 'has', label: 'Has bill' }, { value: 'none', label: 'No bill' }] }]
			: []),
		{
			part: 'refund',
			title: 'Refunds',
			hint: 'Needs link: credits that still need a link to their purchase',
			options: [{ value: 'linked', label: 'Refunds' }, { value: 'needs', label: 'Needs link' }]
		},
		...MORE_PARTS,
		...(store.aiWaiting.length > 0 || (f.ai ?? 'any') !== 'any' ? [{ part: 'ai', title: 'AI', hint: 'Payments whose category the AI picked or wants to change', options: [{ value: 'only', label: 'AI suggested' }] }] : [])
	]);
	const val = (p: string) => (f[p] || 'any') as string;
	const label = (p: Part) => (val(p.part) === 'any' ? p.title : (p.options.find((o) => o.value === val(p.part))?.label ?? p.title));

	let openPart = $state('');
	const openP = $derived(parts.find((p) => p.part === openPart) ?? null);

	function pick(part: string, v: string) {
		store.setFilterPart(part, v);
		openPart = '';
	}
	function btnKeys(e: KeyboardEvent, p: Part) {
		if (e.key === 'Delete' || e.key === 'Backspace') {
			e.preventDefault();
			store.setFilterPart(p.part, 'any');
		} else if (e.key === 'Escape' && openPart) {
			e.preventDefault();
			e.stopPropagation();
			openPart = '';
		}
	}
</script>

<div class="show">
	<div class="btns" role="group" aria-label="Show">
		{#each parts as p (p.part)}
			{@const set = val(p.part) !== 'any'}
			<button
				class="pick"
				class:set
				class:open={openPart === p.part}
				aria-expanded={openPart === p.part}
				aria-controls="show-opts"
				title={p.hint}
				onclick={(e) => {
					const b = e.currentTarget as HTMLElement;
					const h = b.closest('.show')!.getBoundingClientRect();
					originX = b.getBoundingClientRect().left + b.offsetWidth / 2 - h.left;
					openPart = openPart === p.part ? '' : p.part;
				}}
				oncontextmenu={(e) => {
					e.preventDefault();
					store.setFilterPart(p.part, 'any');
				}}
				onkeydown={(e) => btnKeys(e, p)}
				use:press
			>
				<span>{label(p)}</span>
				<svg viewBox="0 0 24 24" aria-hidden="true"><path d="m7 10 5 5 5-5" /></svg>
			</button>
		{/each}
	</div>
	{#if openP}
		<div id="show-opts" class="opts" role="radiogroup" aria-label={openP.title} style="transform-origin: {originX}px 0" transition:popIn={{ duration: 220, scale: 0.9 }} use:glide={{ active: 'button.on', bg: 'var(--accent-container)', radius: 'var(--r-md)' }}>
			{#each [{ value: 'any', label: 'Any' }, ...openP.options] as o (o.value)}
				{@const on = val(openP.part) === o.value}
				<button role="radio" aria-checked={on} class:on onclick={() => pick(openP.part, o.value)}>{o.label}</button>
			{/each}
		</div>
	{/if}
</div>

<style>
	.show {
		display: grid;
		gap: 6px;
	}
	.btns {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.pick {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		height: 30px;
		padding: 0 8px 0 11px;
		border-radius: var(--r-md);
		background: var(--chip);
		color: var(--dim-1);
		font-size: 12px;
		font-weight: 600;
		white-space: nowrap;
		transition: background-color var(--t-fast) var(--ease-out);
	}
	@media (hover: hover) { .pick:hover {
		background: var(--chip-hover);
	} }
	.pick.open {
		background: var(--chip-hover);
		box-shadow: inset 0 0 0 1px var(--border-normal, var(--sep));
	}
	.pick.set {
		background: var(--accent-container);
		color: var(--accent-text);
		font-weight: 700;
	}
	.pick svg {
		width: 14px;
		height: 14px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
		transition: transform var(--t-fast) var(--ease-out);
	}
	.pick.open svg {
		transform: rotate(180deg);
	}
	.opts {
		display: inline-flex;
		flex-wrap: wrap;
		justify-self: start;
		gap: 2px;
		padding: 2px;
		border-radius: var(--r-md);
		background: var(--chip);
	}
	.opts button {
		height: 28px;
		padding: 0 10px;
		border-radius: var(--r-sm);
		font-size: 12px;
		font-weight: 600;
		color: var(--dim-1);
	}
	@media (hover: hover) { .opts button:hover {
		background: var(--fill-hover);
	} }
	.opts button.on {
		background: transparent;
		color: var(--accent-text);
	}
	@media (pointer: coarse) {
		.pick,
		.opts button {
			height: 44px;
		}
	}
</style>
