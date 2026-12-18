<script lang="ts">
	// The widget's bill editor: Item / Qty / Price rows, × to drop a row,
	// "+ Item", and a check of the item total against the payment.
	import { M } from '#lib/store.svelte.ts';
	import { billSum, billValid, parseAmount, type BillRow } from './bill-lines';
	import Icon from '#lib/ui/Icon.svelte';
	import CheckDraw from '#lib/ui/CheckDraw.svelte';
	import { buzz, reduced } from '#lib/motion.ts';

	let {
		rows = $bindable(),
		target = null,
		saveLabel = 'Save bill',
		onsave,
		ondone,
		oncancel
	}: { rows: BillRow[]; target?: number | null; saveLabel?: string; onsave: () => void | Promise<unknown>; ondone?: () => void; oncancel: () => void } = $props();

	// Button to progress: the label turns into a spinner while saving, then a check.
	let st = $state<'idle' | 'work' | 'done'>('idle');
	async function go() {
		if (st !== 'idle') return;
		st = 'work';
		try {
			await onsave();
		} catch {
			st = 'idle';
			return;
		}
		st = 'done';
		buzz('success');
		setTimeout(() => { ondone?.(); st = 'idle'; }, reduced() ? 150 : 700);
	}

	const sum = $derived(billSum(rows));
	const valid = $derived(billValid(rows));
	const diff = $derived(target == null ? null : Math.round((sum - Math.abs(target)) * 100) / 100);
	const r = (n: number) => '₹' + M.formatGrouped(Math.abs(n));
	let grid = $state<HTMLDivElement>();

	function add() {
		rows = [...rows, { d: '', q: '', p: '' }];
		queueMicrotask(() => (grid?.querySelector('.row:last-child input') as HTMLInputElement | null)?.focus());
	}
	function drop(i: number) {
		rows = rows.length > 1 ? rows.filter((_, k) => k !== i) : [{ d: '', q: '', p: '' }];
	}
	function set(i: number, key: 'd' | 'q' | 'p', v: string) {
		rows = rows.map((row, k) => (k === i ? { ...row, [key]: v } : row));
	}
</script>

<div class="editor">
	<div class="grid" bind:this={grid}>
		<span class="h">Item</span><span class="h r">Qty</span><span class="h r">Price</span><span></span>
		{#each rows as row, i (i)}
			<div class="row">
				<input value={row.d} placeholder="Item" aria-label="Item {i + 1}" oninput={(e) => set(i, 'd', (e.currentTarget as HTMLInputElement).value)} />
				<input class="r" value={row.q} placeholder="1" inputmode="decimal" aria-label="Quantity {i + 1}" oninput={(e) => set(i, 'q', (e.currentTarget as HTMLInputElement).value)} />
				<input
					class="r"
					class:bad={row.p !== '' && parseAmount(row.p) === null}
					value={row.p}
					placeholder="0"
					inputmode="decimal"
					aria-label="Price {i + 1}"
					oninput={(e) => set(i, 'p', (e.currentTarget as HTMLInputElement).value)}
					onkeydown={(e) => {
						if (e.key === 'Enter') {
							e.preventDefault();
							if (i === rows.length - 1) add();
						}
					}}
				/>
				<button class="x hit" aria-label="Remove item {i + 1}" onclick={() => drop(i)}><Icon name="close" size={14} /></button>
			</div>
		{/each}
	</div>
	<div class="foot">
		<button class="add" onclick={add}>+ Item</button>
		<span class="check" class:ok={diff !== null && Math.abs(diff) < 0.5} class:off={diff !== null && Math.abs(diff) >= 0.5}>
			Items <span class="num">{r(sum)}</span>{#if target != null}{' · '}payment <span class="num">{r(target)}</span>{#if diff !== null && Math.abs(diff) >= 0.5}{' · '}{diff > 0 ? 'over' : 'short'} by <span class="num">{r(diff)}</span>{/if}{/if}
		</span>
	</div>
	<div class="buttons">
		<button class="btn primary prog" class:work={st === 'work'} class:done={st === 'done'} disabled={!valid || st !== 'idle'} onclick={go} aria-busy={st === 'work'}>
			<span class="lab">{saveLabel}</span>
			{#if st === 'work'}<span class="spin" aria-label="Saving"></span>{:else if st === 'done'}<span class="ok"><CheckDraw size={18} /></span>{/if}
		</button>
		<button class="btn" onclick={oncancel}>Cancel</button>
	</div>
</div>

<style>
	.editor {
		display: grid;
		gap: 8px;
	}
	.grid {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 56px 88px 28px;
		gap: 4px 6px;
		align-items: center;
	}
	.row {
		display: contents;
	}
	.h {
		font-size: 11px;
		font-weight: 600;
		color: var(--dim-3);
	}
	.r {
		text-align: right;
	}
	input {
		min-width: 0;
		height: 32px;
		padding: 0 8px;
		border-radius: var(--r-sm);
		background: var(--raised);
		border: 1px solid transparent;
		font-size: 13px;
	}
	input.r {
		font-family: var(--mono);
	}
	input:focus {
		border-color: var(--accent);
	}
	input.bad {
		border-color: var(--debit);
	}
	input::placeholder {
		color: var(--dim-4);
	}
	.x {
		width: 28px;
		height: 28px;
		border-radius: var(--r-sm);
		display: grid;
		place-items: center;
		color: var(--dim-2);
	}
	.x:hover {
		background: var(--debit-container);
		color: var(--debit);
	}
	.foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
		flex-wrap: wrap;
	}
	.add {
		font-size: 13px;
		font-weight: 700;
		color: var(--accent-text);
		padding: 4px 8px;
		border-radius: var(--r-sm);
	}
	.add:hover {
		background: var(--accent-container);
	}
	.check {
		font-size: 12px;
		color: var(--dim-2);
	}
	.check.ok {
		color: var(--credit);
	}
	.check.off {
		color: var(--pending);
	}
	.buttons {
		display: flex;
		gap: 6px;
	}
	.btn {
		min-height: 32px;
		padding: 0 12px;
		border-radius: var(--r-md);
		font-size: 13px;
		font-weight: 700;
		background: var(--chip);
	}
	.btn.primary {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.btn:disabled {
		opacity: 0.45;
	}
	.prog { position: relative; transition: min-width var(--t-slow) var(--ease-spring), border-radius var(--t-slow) var(--ease-spring); }
	.prog.work, .prog.done { border-radius: 999px; }
	.prog.work .lab, .prog.done .lab { opacity: 0; }
	.prog .lab { transition: opacity var(--t-fast) linear; }
	.spin, .ok { position: absolute; inset: 0; display: grid; place-items: center; }
	.spin::before { content: ''; width: 16px; height: 16px; border-radius: 50%; border: 2.5px solid currentColor; border-right-color: transparent; animation: prog-spin 700ms linear infinite; }
	@keyframes prog-spin { to { transform: rotate(360deg); } }
	@media (prefers-reduced-motion: reduce) { .spin::before { animation-duration: 1800ms; } }
</style>
