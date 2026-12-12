<!-- Pick a category by touch: a grid of top categories with their icons; a
     category with subcategories opens them. Ordered by the payment's direction. -->
<script lang="ts">
	import CatRing from './CatRing.svelte';
	import { buzz } from './haptics.ts';
	import { category, categoryLabel, ledger, type Category } from './ledger.svelte.ts';

	let {
		value,
		direction = 'out',
		onchange
	}: { value: string; direction?: 'in' | 'out'; onchange: (id: string) => void } = $props();

	const OUT = ['expense', 'transfer', 'lent', 'repaid', 'borrowed', 'loan_disbursal', 'adjustment', 'refund', 'reimbursement', 'income'];
	const IN = ['income', 'refund', 'reimbursement', 'transfer', 'borrowed', 'repaid', 'loan_disbursal', 'lent', 'adjustment', 'expense'];

	let open = $state(false);
	let parent = $state<Category | null>(null);

	const live = $derived(ledger.categories.filter((c) => !c.archived));
	const tops = $derived.by(() => {
		const order = direction === 'in' ? IN : OUT;
		const rank = (c: Category) => {
			const i = order.indexOf(c.flow);
			return i < 0 ? 99 : i;
		};
		return live
			.filter((c) => !c.parent_id)
			.map((t, i) => ({ t, i }))
			.sort((a, b) => rank(a.t) - rank(b.t) || a.i - b.i)
			.map(({ t }) => t);
	});
	const children = $derived(parent ? live.filter((c) => c.parent_id === parent!.id) : []);

	function choose(c: Category) {
		const kids = live.filter((k) => k.parent_id === c.id);
		if (!parent && kids.length) {
			buzz('tap');
			parent = c;
			return;
		}
		open = false;
		parent = null;
		onchange(c.id);
	}

	function toggle() {
		open = !open;
		const cur = category(value);
		parent = open && cur?.parent_id ? (category(cur.parent_id) ?? null) : null;
		buzz('tap');
	}
</script>

<button type="button" class="current" onclick={toggle} aria-expanded={open}>
	<CatRing id={value || null} size={36} />
	<span class="label">{value ? categoryLabel(value) : 'Pick a category'}</span>
	<span class="change">{open ? 'Close' : 'Change'}</span>
</button>

{#if open}
	<div class="picker">
		{#if parent}
			<button type="button" class="crumb" onclick={() => (parent = null)}>
				<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M15 6l-6 6 6 6" /></svg>All categories
			</button>
			<div class="grid">
				<button type="button" class="cell" class:on={value === parent.id} onclick={() => choose(parent!)}>
					<CatRing id={parent.id} size={44} />
					<span>{parent.name} (general)</span>
				</button>
				{#each children as c (c.id)}
					<button type="button" class="cell" class:on={value === c.id} onclick={() => choose(c)}>
						<CatRing id={c.id} size={44} badge={false} />
						<span>{c.name}</span>
					</button>
				{/each}
			</div>
		{:else}
			<div class="grid">
				{#each tops as c (c.id)}
					<button
						type="button"
						class="cell"
						class:on={value === c.id || category(value)?.parent_id === c.id}
						onclick={() => choose(c)}
					>
						<CatRing id={c.id} size={44} />
						<span>{c.name}</span>
					</button>
				{/each}
			</div>
		{/if}
	</div>
{/if}

<style>
	.current {
		display: flex;
		width: 100%;
		justify-content: flex-start;
		gap: var(--s-3);
		padding: var(--s-2) var(--s-3) var(--s-2) var(--s-2);
		border-radius: var(--radius);
		background: var(--surface);
		min-height: 56px;
		text-align: left;
	}
	.label {
		flex: 1;
		min-width: 0;
		font-weight: 650;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.change {
		color: var(--accent-ink);
		font-size: var(--t-sm);
	}
	.picker {
		margin-top: var(--s-2);
	}
	.crumb {
		background: none;
		padding: 0 var(--s-2) 0 0;
		color: var(--muted);
		min-height: 40px;
		gap: 2px;
	}
	.crumb svg {
		width: 18px;
		height: 18px;
	}
	.grid {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(92px, 1fr));
		gap: var(--s-1);
	}
	.cell {
		display: grid;
		justify-items: center;
		align-content: start;
		gap: 6px;
		padding: var(--s-3) var(--s-1) var(--s-2);
		min-height: 96px;
		border-radius: var(--radius);
		background: transparent;
		font-size: var(--t-xs);
		font-weight: 600;
		line-height: 1.2;
		text-align: center;
	}
	.cell:active {
		background: var(--press);
	}
	.cell.on {
		background: rgb(var(--accent-rgb) / 0.14);
		color: var(--accent-ink);
	}
</style>
