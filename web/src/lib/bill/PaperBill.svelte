<!-- The widget's paper bill: perforation, shop and day, every item with its
     photo, quantity and amount, the charges, a dashed rule and TOTAL.
     With `editable`, tap a value to change it in place (bill.edit). -->
<script lang="ts">
	import type { Bill, BillItem } from '../bills.ts';
	import { run } from '../ledger.svelte.ts';
	import { inr } from '../money.ts';
	import { buzz } from '../haptics.ts';
	import { extraLines, paperLines, paperSub } from './paper.ts';

	let { bill, editable = false, max = 1000 }: { bill: Bill; editable?: boolean; max?: number } = $props();

	const lines = $derived(paperLines(bill));
	const shown = $derived(lines.slice(0, max));
	const extras = $derived(extraLines(bill));
	const sub = $derived(paperSub(bill));
	// Money saved: the bill's own figure, else each item's MRP above its price.
	const saved = $derived(
		bill.details?.saved
			? Math.round(bill.details.saved * 100)
			: (bill.details?.items ?? []).reduce((a, i) => a + (i.original && i.amount != null && i.original > i.amount ? Math.round((i.original - i.amount) * 100) : 0), 0)
	);

	// What is being edited: 'title', 'date', 'total', `item:<i>`, 'new'.
	let editing = $state<string | null>(null);
	let f = $state({ text: '', qty: '', amount: '' });
	let busy = $state(false);
	let error = $state('');

	// Editing starts where the tap was: the field takes the focus.
	function focus(n: HTMLInputElement) {
		n.focus();
		if (n.type !== 'date') n.select();
	}
	const money = (m: number | null) => (m == null ? '' : inr(m));

	async function save(args: Record<string, unknown>) {
		busy = true;
		error = '';
		try {
			await run('bill.edit', { id: bill.id, ...args }, 'Bill changed');
			buzz('select');
			editing = null;
		} catch (e) {
			buzz('warn');
			error = (e as Error).message;
		} finally {
			busy = false;
		}
	}
	function num(s: string): number | undefined {
		const v = Number(s.replace(/[,₹\s]/g, ''));
		return s.trim() === '' || !Number.isFinite(v) ? undefined : v;
	}
	function start(what: string, text = '', qty = '', amount = '') {
		if (!editable || busy) return;
		buzz('tap');
		f = { text, qty, amount };
		editing = what;
	}
	function items(): BillItem[] {
		return (bill.details?.items ?? []).map((x) => ({ ...x }));
	}
	function saveItem(i: number | null) {
		const all = items();
		const desc = f.text.trim().replace(/\s+/g, ' ');
		const qty = num(f.qty);
		let amount = num(f.amount);
		if (i === null) {
			if (!desc) return void (editing = null);
			all.push({ description: desc, qty: qty ?? 1, amount: amount ?? 0 });
		} else {
			const it = all[i];
			// A changed quantity keeps the price of one, like the widget.
			if (amount === undefined && qty !== undefined && it.qty && it.amount != null) amount = Math.round((it.amount / it.qty) * qty * 100) / 100;
			all[i] = { ...it, description: desc || it.description, qty: qty ?? it.qty, amount: amount ?? it.amount };
		}
		save({ details: { items: all } });
	}
	function dropItem(i: number) {
		const all = items();
		all.splice(i, 1);
		save({ details: { items: all } });
	}
	function key(e: KeyboardEvent, done: () => void) {
		if (e.key === 'Enter') (e.preventDefault(), done());
		if (e.key === 'Escape') editing = null;
	}
</script>

<div class="paper" class:editable>
	<div class="perf" aria-hidden="true"></div>

	{#if editing === 'title'}
		<input class="in title-in" bind:value={f.text} maxlength="120" onkeydown={(e) => key(e, () => save({ merchant: f.text }))} onblur={() => save({ merchant: f.text })} use:focus />
	{:else}
		<button class="title" disabled={!editable} onclick={() => start('title', bill.merchant ?? '')}>{bill.merchant?.trim() || 'Receipt'}</button>
	{/if}

	{#if editing === 'date'}
		<input class="in" type="date" bind:value={f.text} onchange={() => f.text && save({ date: f.text })} use:focus />
	{:else if sub || editable}
		<button class="sub" disabled={!editable} onclick={() => start('date', bill.bill_on ?? '')}>{sub || 'Add the date'}</button>
	{/if}

	<ul class="lines">
		{#each shown as l (l.i)}
			{#if editing === `item:${l.i}`}
				<li class="edit-row">
					<input class="in grow" bind:value={f.text} aria-label="Item" onkeydown={(e) => key(e, () => saveItem(l.i))} use:focus />
					<input class="in qty" bind:value={f.qty} inputmode="decimal" aria-label="Quantity" onkeydown={(e) => key(e, () => saveItem(l.i))} />
					<input class="in amt" bind:value={f.amount} inputmode="decimal" aria-label="Amount" onkeydown={(e) => key(e, () => saveItem(l.i))} />
					<span class="acts">
						<button class="a" disabled={busy} onclick={() => saveItem(l.i)}>Save</button>
						<button class="a danger" disabled={busy} onclick={() => dropItem(l.i)}>Remove</button>
					</span>
				</li>
			{:else}
				{@const it = bill.details?.items?.[l.i]}
				<li>
					<button class="row" disabled={!editable} onclick={() => start(`item:${l.i}`, l.text, it?.qty != null ? String(it.qty) : '', it?.amount != null ? String(it.amount) : '')}>
						{#if l.photo}<img class="thumb" src={l.photo} alt="" />{/if}
						<span class="t">{l.text}</span>
						{#if l.qty}<span class="q">{l.qty}</span>{/if}
						<span class="m">{money(l.amount_minor)}</span>
					</button>
					{#if it?.category?.category || (it?.original && it?.amount != null && it.original > it.amount)}
						<span class="meta">
							{#if it?.category?.category}<span class="chip">{it.category.category}{it.category.subcategory ? ` › ${it.category.subcategory}` : ''}{it.category.from === 'bill' ? ' (bill)' : ''}</span>{/if}
							{#if it?.rate != null && it?.qty != null && Number(it.qty) !== 1}<span>@ {inr(Math.round(it.rate * 100))}</span>{/if}
							{#if it?.original && it?.amount != null && it.original > it.amount}<s>{inr(Math.round(it.original * 100))}</s><span class="save">−{inr(Math.round((it.original - it.amount) * 100))}</span>{/if}
						</span>
					{/if}
				</li>
			{/if}
		{/each}
		{#if lines.length > shown.length}<li class="more">+ {lines.length - shown.length} more</li>{/if}
		{#if editing === 'new'}
			<li class="edit-row">
				<input class="in grow" bind:value={f.text} placeholder="Item" aria-label="Item" onkeydown={(e) => key(e, () => saveItem(null))} use:focus />
				<input class="in qty" bind:value={f.qty} placeholder="Qty" inputmode="decimal" aria-label="Quantity" onkeydown={(e) => key(e, () => saveItem(null))} />
				<input class="in amt" bind:value={f.amount} placeholder="₹" inputmode="decimal" aria-label="Amount" onkeydown={(e) => key(e, () => saveItem(null))} />
				<span class="acts"><button class="a" disabled={busy} onclick={() => saveItem(null)}>Add</button></span>
			</li>
		{:else if editable}
			<li><button class="add" onclick={() => start('new')}>+ Add item</button></li>
		{/if}
		{#each extras as x (x.label)}
			<li class="extra"><span class="t">{x.label}</span><span class="m">{x.amount_minor < 0 ? '−' : ''}{inr(Math.abs(x.amount_minor))}</span></li>
		{/each}
	</ul>

	<div class="rule" aria-hidden="true"></div>
	<div class="total">
		<span class="lab">TOTAL</span>
		{#if editing === 'total'}
			<input class="in amt" bind:value={f.amount} inputmode="decimal" aria-label="Total" onkeydown={(e) => key(e, () => save({ total: num(f.amount) }))} onblur={() => num(f.amount) !== undefined && save({ total: num(f.amount) })} use:focus />
		{:else}
			<button class="v" disabled={!editable} onclick={() => start('total', '', '', bill.total_minor != null ? String(bill.total_minor / 100) : '')}>{money(bill.total_minor) || '—'}</button>
		{/if}
	</div>
	{#if lines.length}
		<dl class="sum">
			<div><dt>Item total</dt><dd>{inr(lines.reduce((a, l) => a + (l.amount_minor ?? 0), 0))}</dd></div>
			{#if bill.details?.discount}<div><dt>Discount</dt><dd>−{inr(Math.round(Math.abs(bill.details.discount) * 100))}</dd></div>{/if}
			{#if bill.details?.round_off}<div><dt>Round off</dt><dd>{inr(Math.round(bill.details.round_off * 100))}</dd></div>{/if}
			<div><dt>Number of items</dt><dd>{lines.length}</dd></div>
		</dl>
		{#if saved > 0}<p class="saved">You saved {inr(saved)}</p>{/if}
	{/if}
	{#each bill.details?.warnings ?? [] as w (w)}<p class="warn">! {w}</p>{/each}
	{#if error}<p class="err" role="alert">{error}</p>{/if}
</div>

<style>
	.meta {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
		padding: 0 0 6px;
		font-size: 11px;
		color: var(--quiet);
	}
	.chip {
		padding: 1px 8px;
		border-radius: 999px;
		border: 1px solid rgb(var(--fg-rgb) / 0.14);
	}
	.save,
	.saved {
		color: var(--in);
	}
	.sum {
		margin: 8px 0 0;
		display: grid;
		gap: 2px;
		color: var(--quiet);
	}
	.sum div {
		display: flex;
		justify-content: space-between;
	}
	.sum dd {
		margin: 0;
	}
	.saved,
	.warn {
		margin: 8px 0 0;
	}
	.warn {
		color: var(--warn);
	}
	.paper {
		--quiet: color-mix(in srgb, var(--fg) 62%, transparent);
		--ink: color-mix(in srgb, var(--fg) 88%, transparent);
		position: relative;
		padding: 18px 14px 12px;
		border-radius: 8px;
		background: rgb(var(--fg-rgb) / 0.04);
		border: 1px solid rgb(var(--fg-rgb) / 0.1);
		font-family: ui-monospace, 'JetBrains Mono', 'Cascadia Mono', Menlo, monospace;
		font-size: 12px;
		font-variant-numeric: tabular-nums;
		color: var(--ink);
	}
	/* The perforation along the top, as on the widget's paper. */
	.perf {
		position: absolute;
		top: 6px;
		left: 12px;
		right: 12px;
		height: 4px;
		background: radial-gradient(circle, rgb(var(--fg-rgb) / 0.12) 2px, transparent 2.5px) 0 0 / 10px 4px repeat-x;
	}
	button {
		all: unset;
		box-sizing: border-box;
	}
	/* Read-only paper is not "disabled" to the eye. */
	button:disabled {
		opacity: 1;
		color: inherit;
	}
	.title:disabled,
	.v:disabled {
		color: var(--fg);
	}
	.editable button:not(:disabled) {
		cursor: pointer;
	}
	.editable button:not(:disabled):hover,
	.editable button:focus-visible {
		background: rgb(var(--fg-rgb) / 0.06);
		border-radius: 4px;
	}
	button:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 1px;
	}
	.title {
		display: block;
		width: 100%;
		font-weight: 700;
		letter-spacing: 0.03em;
		color: var(--fg);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sub {
		display: block;
		color: var(--quiet);
		font-size: 11px;
		margin-top: 2px;
	}
	.lines {
		list-style: none;
		margin: 8px 0 0;
		padding: 0;
		display: grid;
		gap: 3px;
	}
	.row,
	.extra {
		display: flex;
		align-items: center;
		gap: 8px;
		width: 100%;
		min-height: 22px;
		font-size: 11.5px;
	}
	.thumb {
		flex: none;
		width: 30px;
		height: 30px;
		object-fit: cover;
		border-radius: 5px;
		background: #fff;
	}
	.t {
		flex: 1;
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.q,
	.extra,
	.more {
		color: var(--quiet);
	}
	.m {
		flex: none;
		text-align: right;
	}
	.more {
		font-size: 11px;
	}
	.add {
		color: var(--accent-ink);
		font-size: 11.5px;
		padding: 2px 0;
	}
	.rule {
		height: 1px;
		margin: 8px 0 2px;
		background: repeating-linear-gradient(90deg, rgb(var(--fg-rgb) / 0.22) 0 4px, transparent 4px 8px);
	}
	.total {
		display: flex;
		justify-content: space-between;
		align-items: center;
		min-height: 24px;
	}
	.lab {
		color: var(--quiet);
		font-size: 11px;
		font-weight: 700;
		letter-spacing: 0.1em;
	}
	.v {
		font-size: 14px;
		font-weight: 700;
		color: var(--fg);
	}
	.edit-row {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		align-items: center;
		padding: 4px 0;
	}
	.in {
		font: inherit;
		color: var(--fg);
		background: var(--bg);
		border: 1px solid var(--line);
		border-radius: 6px;
		padding: 6px 8px;
		min-height: 36px;
	}
	.title-in {
		width: 100%;
		font-weight: 700;
	}
	.grow {
		flex: 1 1 140px;
	}
	.qty {
		width: 64px;
	}
	.amt {
		width: 96px;
		text-align: right;
	}
	.acts {
		display: flex;
		gap: 12px;
	}
	.a {
		color: var(--accent-ink);
		padding: 6px 2px;
		font-family: var(--font);
		font-size: 13px;
	}
	.a.danger {
		color: var(--danger);
	}
	.err {
		color: var(--danger);
		font-family: var(--font);
		margin: 6px 0 0;
	}
</style>
