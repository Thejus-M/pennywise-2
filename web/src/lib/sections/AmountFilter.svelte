<script lang="ts">
	// Four ranges with their number of payments, or a range of your own: From and To (1.5k, 2l and 1cr work).
	import { store, M } from '#lib/store.svelte.ts';

	let minText = $state('');
	let maxText = $state('');
	$effect(() => {
		minText = store.filter.min == null ? '' : M.formatGrouped(store.filter.min);
		maxText = store.filter.max == null ? '' : M.formatGrouped(store.filter.max);
	});
	/** The two ends together, the smaller one first. */
	function apply() {
		let lo = M.parseAmountInput(minText) || null;
		let hi = M.parseAmountInput(maxText) || null;
		if (lo != null && hi != null && lo > hi) [lo, hi] = [hi, lo];
		set(lo, hi);
		// The same value again leaves the filter as it is: the field still gets its clean text.
		minText = lo == null ? '' : M.formatGrouped(lo);
		maxText = hi == null ? '' : M.formatGrouped(hi);
	}
	function set(min: number | null, max: number | null) {
		if (min !== (store.filter.min ?? null)) store.setFilterPart('min', min);
		if (max !== (store.filter.max ?? null)) store.setFilterPart('max', max);
	}
	const RANGES: { label: string; min: number | null; max: number | null }[] = [
		{ label: 'Under ₹500', min: null, max: 500 },
		{ label: '₹500 to ₹5,000', min: 500, max: 5000 },
		{ label: '₹5,000 to ₹20,000', min: 5000, max: 20000 },
		{ label: 'Over ₹20,000', min: 20000, max: null }
	];
	const sizes = $derived(store.listWith({ min: null, max: null }).map((t: any) => Math.abs(Number(t.amount))));
	const count = (r: (typeof RANGES)[number]) => sizes.filter((n) => n >= (r.min ?? 0) && n <= (r.max ?? Infinity)).length;
	const isOn = (r: (typeof RANGES)[number]) => (store.filter.min ?? null) === r.min && (store.filter.max ?? null) === r.max;
</script>

<div class="amount">
	<div class="ranges" role="group" aria-label="Quick ranges">
		{#each RANGES as r (r.label)}
			{@const n = count(r)}
			<button type="button" class:on={isOn(r)} aria-pressed={isOn(r)} onclick={() => (isOn(r) ? set(null, null) : set(r.min, r.max))}>
				<b>{r.label}</b><span>{n} {n === 1 ? 'payment' : 'payments'}</span>
			</button>
		{/each}
	</div>
	<div class="own">
		<label>From<span class="box"><i aria-hidden="true">₹</i><input inputmode="decimal" placeholder="0" aria-label="Minimum amount" bind:value={minText} onchange={apply} /></span></label>
		<label>To<span class="box"><i aria-hidden="true">₹</i><input inputmode="decimal" placeholder={store.filterBounds?.max ? M.formatGrouped(store.filterBounds.max).replace(/\.00$/, '') : 'any'} aria-label="Maximum amount" bind:value={maxText} onchange={apply} /></span></label>
	</div>
</div>

<style>
	.amount { display: grid; gap: 14px; }
	.ranges { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
	button { display: grid; gap: 2px; min-height: 60px; padding: 10px 12px; border-radius: var(--r-lg); background: var(--chip); text-align: left; transition: background-color var(--t-fast) var(--ease-out); }
	@media (hover: hover) { button:hover { background: var(--chip-hover); } }
	b { font-size: 14px; font-weight: 650; }
	button span { color: var(--dim-2); font-size: 12.5px; }
	button.on { background: var(--accent-container); color: var(--accent-text); }
	button.on span { color: inherit; }
	.own { display: grid; grid-template-columns: 1fr 1fr; gap: 8px; }
	label { display: grid; gap: 6px; min-width: 0; color: var(--dim-1); font-size: 13px; font-weight: 600; }
	.box { display: flex; align-items: center; gap: 6px; min-width: 0; height: 46px; padding: 0 12px; border: 1px solid var(--border-normal); border-radius: var(--r-md); }
	.box:focus-within { border-color: var(--accent); }
	i { color: var(--dim-2); font-style: normal; }
	input { flex: 1; width: 0; min-width: 0; height: 100%; border: 0; background: none; color: var(--fg); font: inherit; font-size: 16px; font-variant-numeric: tabular-nums; outline: none; }
	input::placeholder { color: var(--dim-4); }
</style>
