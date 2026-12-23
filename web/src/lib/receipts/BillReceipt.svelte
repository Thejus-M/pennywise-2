<script lang="ts">
	// The bill as a printed receipt (the widget's view): shop, rules, date and
	// time, Item / Qty / Rate / Amount, the category under each item, then every
	// line under the items, the grand total, and whether the parts add up.
	// Every number comes from `slipLines`, so a draft (the editor's rows) shows
	// its totals live.
	import { M } from '#lib/store.svelte.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import ItemThumb from '#lib/ui/ItemThumb.svelte';
	import { slipLines, checkLine } from './bill-lines.ts';

	let {
		receipt,
		txn = null,
		ontoggle,
		toggleLabel = 'Show the table'
	}: { receipt: any; txn?: any; ontoggle?: () => void; toggleLabel?: string } = $props();

	const items = $derived<any[]>(receipt.items ?? []);
	const s = $derived(slipLines(receipt));
	const check = $derived(checkLine(s));
	const money = (n: number) => n.toLocaleString('en-IN', { minimumFractionDigits: 2, maximumFractionDigits: 2 });
	const qtyText = (q: number) => (Number.isInteger(q) ? String(q) : String(Math.round(q * 1000) / 1000));
	const itemsSum = $derived(Math.round(items.reduce((a, it) => a + (Number(it.amount) || 0), 0) * 100) / 100);
	const grand = $derived(s.printed ?? s.computed);
	const billCat = $derived(receipt.category?.category ? receipt.category : null);
	const discount = $derived(s.lines.find((l) => l.kind === 'discount'));
	const round = $derived(s.lines.find((l) => l.kind === 'round'));
	const middle = $derived(s.lines.filter((l) => l.kind === 'fee' || l.kind === 'tax'));

	/** The category of one item and where it came from. */
	function catOf(it: any): { cat: string; sub: string; src: string } | null {
		if (it.category) return { cat: it.category, sub: it.subcategory ?? '', src: 'bill' };
		if (txn?.category) return { cat: txn.category, sub: txn.subcategory ?? '', src: 'payment' };
		if (billCat) return { cat: billCat.category, sub: billCat.subcategory ?? '', src: txn ? 'bill' : 'suggested' };
		return null;
	}
	const rate = (it: any) => {
		const q = Number(it.qty) || 1;
		const r = it.rate != null ? Number(it.rate) : (Number(it.amount) || 0) / q;
		return Number.isFinite(r) ? r : 0;
	};
</script>

<article class="rc" aria-label="Receipt of {receipt.merchant || 'the bill'}">
	<header>
		<h3>{receipt.merchant || 'Bill'}</h3>
		{#if ontoggle}
			<button class="tg" type="button" aria-label={toggleLabel} title={toggleLabel} onclick={ontoggle}>▾</button>
		{/if}
	</header>
	<div class="rule dbl" aria-hidden="true"></div>
	{#if receipt.date || receipt.time}
		<p class="when">
			{#if receipt.date}<span>Date: <b>{M.formatDate(receipt.date)}</b></span>{/if}
			{#if receipt.time}<span>Time: <b>{M.formatClock(receipt.time)}</b></span>{/if}
		</p>
		<div class="rule dash" aria-hidden="true"></div>
	{/if}

	<div class="row head"><span class="d">ITEM</span><span class="q">QTY</span><span class="r">RATE</span><span class="a">AMOUNT</span></div>
	<div class="rule dash" aria-hidden="true"></div>

	{#each items as it, i (it.line ?? i)}
		{@const q = Number(it.qty) || 1}
		{@const c = catOf(it)}
		<div class="item">
			<div class="row">
				<span class="d">{#if it.photo && receipt.id}<ItemThumb id={receipt.id} line={it.line} />{/if}<span class="nm">{it.description || it.name || 'Item'}</span></span>
				<span class="q">{qtyText(q)}</span>
				<span class="r">{money(rate(it))}</span>
				<span class="a">{money(Number(it.amount) || 0)}</span>
			</div>
			{#if c}
				<span class="cat"><CatAvatar category={c.cat} sub={c.sub} amount={-1} size={16} badge={false} />{c.cat}{c.sub ? ' › ' + c.sub : ''}<em>({c.src})</em></span>
			{/if}
		</div>
	{:else}
		<p class="none">No items on this bill yet.</p>
	{/each}

	<div class="rule dash" aria-hidden="true"></div>
	<dl class="tot">
		<dt>Item total</dt><dd>{money(itemsSum)}</dd>
		<dt>Discount</dt><dd>{discount?.amount ? '-' + money(Math.abs(discount.amount)) : '—'}</dd>
		{#each middle as l, i (i)}
			<dt>{l.label}{#if l.workedOut}<small> (worked out)</small>{/if}</dt>
			<dd>{l.note === 'free' ? 'free' : money(Number(l.amount) || 0)}{#if l.note && l.note !== 'free'}<small> {l.note}</small>{/if}</dd>
		{/each}
		<dt>Round off</dt><dd>{round?.amount ? money(round.amount) : '—'}</dd>
		<dt>Number of Items</dt><dd>{items.length}</dd>
	</dl>
	<div class="rule dbl" aria-hidden="true"></div>
	<div class="grand"><span>GRAND TOTAL</span><b>₹{money(grand)}</b></div>
	<p class="check" class:bad={!check.ok}>{check.text}</p>
	{#if s.taxDoubtful}<p class="check bad">These tax lines look wrong as read. Check them against the bill.</p>{/if}
</article>

<style>
	.rc {
		container-type: inline-size;
		font-family: var(--mono, ui-monospace, monospace);
		font-size: 13px;
		line-height: 1.45;
		background: var(--raised, var(--chip));
		color: var(--fg);
		border-radius: var(--r-md);
		padding: 14px 16px 12px;
		display: grid;
		gap: 6px;
		min-width: 0;
	}
	header {
		display: flex;
		align-items: center;
		justify-content: center;
		position: relative;
	}
	h3 {
		margin: 0;
		font-size: 15px;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		text-align: center;
		padding: 0 36px;
		overflow-wrap: anywhere;
	}
	.tg {
		position: absolute;
		right: 0;
		top: -2px;
		width: 32px;
		height: 32px;
		border-radius: 50%;
		background: var(--chip);
		color: var(--dim-1);
	}
	.tg:hover {
		background: var(--fill-hover);
	}
	.rule {
		height: 0;
		border: 0;
		margin: 2px 0;
		border-top: 1px dashed var(--dim-3, rgb(127 127 127 / 0.5));
	}
	.rule.dbl {
		border-top: 4px double var(--dim-3, rgb(127 127 127 / 0.5));
	}
	.when {
		display: flex;
		justify-content: center;
		gap: 22px;
		margin: 0;
		color: var(--dim-1);
		flex-wrap: wrap;
	}
	.when b {
		font-weight: 500;
		color: var(--fg);
	}
	.row {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 3em 5.8em 6.4em;
		column-gap: 10px;
		align-items: baseline;
	}
	.row > * {
		min-width: 0;
	}
	.row .q,
	.row .r,
	.row .a {
		text-align: right;
		font-variant-numeric: tabular-nums;
	}
	.row.head {
		color: var(--dim-1);
		font-weight: 700;
		letter-spacing: 0.04em;
	}
	.row .d {
		overflow-wrap: anywhere;
		display: flex;
		align-items: flex-start;
		gap: 8px;
	}
	.row .nm {
		min-width: 0;
	}
	.row .a {
		color: var(--credit, var(--accent));
	}
	.item {
		display: grid;
		gap: 3px;
		padding: 5px 0;
	}
	.cat {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		justify-self: start;
		padding: 2px 10px 2px 6px;
		border-radius: 999px;
		background: var(--chip);
		color: var(--dim-1);
		font-size: 12px;
		max-width: 100%;
		flex-wrap: wrap;
	}
	.cat em {
		font-style: normal;
		color: var(--dim-2);
	}
	.none {
		margin: 8px 0;
		color: var(--dim-2);
	}
	.tot {
		margin: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		gap: 2px 14px;
		color: var(--dim-1);
	}
	.tot dd {
		margin: 0;
		text-align: right;
		font-variant-numeric: tabular-nums;
		color: var(--credit, var(--accent));
	}
	.tot small {
		color: var(--dim-2);
		font-size: 11px;
	}
	.grand {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: 12px;
		font-size: 16px;
		font-weight: 700;
	}
	.grand b {
		font-size: 20px;
		color: var(--credit, var(--accent));
		font-variant-numeric: tabular-nums;
	}
	.check {
		margin: 0;
		text-align: right;
		color: var(--credit, var(--accent));
		font-size: 12px;
	}
	.check.bad {
		color: var(--warn, #c80);
	}
	/* Narrow: Rate goes first (it is Amount / Qty); Qty stays. */
	@container (max-width: 340px) {
		.row {
			grid-template-columns: minmax(0, 1fr) 2.6em 6em;
		}
		.row .r {
			display: none;
		}
	}
</style>
