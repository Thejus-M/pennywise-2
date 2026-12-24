<script lang="ts">
	// Min and Max (1.5k, 2l, 1cr; the wheel steps by 100, Shift by 1,000) and three quick ranges.
	import { store, M } from '#lib/store.svelte.ts';

	let minText = $state('');
	let maxText = $state('');
	$effect(() => {
		minText = store.filter.min == null ? '' : M.formatGrouped(store.filter.min);
		maxText = store.filter.max == null ? '' : M.formatGrouped(store.filter.max);
	});
	function setAmount(part: 'min' | 'max', text: string) {
		const v = M.parseAmountInput(text);
		store.setFilterPart(part, part === 'min' && v === 0 ? null : v);
	}
	function wheel(part: 'min' | 'max', e: WheelEvent) {
		e.preventDefault();
		const step = e.shiftKey ? 1000 : 100;
		const cur = Number(store.filter[part] ?? 0);
		const next = Math.max(0, cur + (e.deltaY < 0 ? step : -step));
		store.setFilterPart(part, next === 0 && part === 'min' ? null : next);
	}
	const ranges: { id: string; label: string; title: string; min: number | null; max: number | null }[] = [
		{ id: 'lt', label: '<500', title: 'Under 500', min: null, max: 500 },
		{ id: 'mid', label: '500–5k', title: '500 to 5,000', min: 500, max: 5000 },
		{ id: 'gt', label: '>5k', title: 'Over 5,000', min: 5000, max: null }
	];
	const isOn = (r: (typeof ranges)[number]) => (store.filter.min ?? null) === r.min && (store.filter.max ?? null) === r.max;
	function range(r: (typeof ranges)[number]) {
		const on = isOn(r);
		store.setFilterPart('min', on ? null : r.min);
		store.setFilterPart('max', on ? null : r.max);
	}
</script>

<div class="amount">
	<input placeholder="Min" inputmode="decimal" aria-label="Minimum amount" bind:value={minText}
		onchange={() => setAmount('min', minText)} onwheel={(e) => wheel('min', e)} />
	<span class="to" aria-hidden="true">–</span>
	<input placeholder={store.filterBounds?.max ? M.formatGrouped(store.filterBounds.max) : 'Max'} inputmode="decimal" aria-label="Maximum amount"
		bind:value={maxText} onchange={() => setAmount('max', maxText)} onwheel={(e) => wheel('max', e)} />
	<div class="seg" role="group" aria-label="Quick ranges">
		{#each ranges as r (r.id)}
			<button class:on={isOn(r)} aria-pressed={isOn(r)} title={r.title} onclick={() => range(r)}>{r.label}</button>
		{/each}
	</div>
</div>

<style>
	.amount {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
	}
	input {
		width: 76px;
		height: 30px;
		padding: 0 10px;
		box-sizing: border-box;
		border-radius: var(--r-md);
		background: var(--chip);
		border: 1px solid transparent;
		text-align: right;
		font-family: var(--mono);
		font-size: 12px;
	}
	input:focus {
		border-color: var(--accent);
		outline: none;
	}
	input::placeholder {
		color: var(--dim-4);
	}
	.to {
		color: var(--dim-3);
	}
	.seg {
		display: inline-flex;
		gap: 2px;
		padding: 2px;
		border-radius: var(--r-md);
		background: var(--chip);
	}
	.seg button {
		height: 26px;
		padding: 0 8px;
		border-radius: var(--r-sm);
		font-size: 12px;
		font-weight: 600;
		color: var(--dim-1);
	}
	@media (hover: hover) { .seg button:hover {
		background: var(--fill-hover);
	} }
	.seg button.on {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	@media (pointer: coarse) {
		input,
		.seg button {
			height: 44px;
		}
	}
</style>
