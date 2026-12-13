<script lang="ts">
	// The bill slip: a torn top edge, every item (names wrap), then the bill's own lines (discount, charges, GST, round off)
	// and the total. Lines pennywise worked out so the bill adds up carry a
	// small mark. When the lines still do not add up, the gap shows, with a
	// button that fills it in (txdb receipt-balance).
	import { M, store } from '#lib/store.svelte.ts';
	import { slipLines } from './bill-lines.ts';
	import { countUp, firstTime } from '#lib/motion.ts';
	import { untrack } from 'svelte';

	// readonly: the slip only shows the bill (the row panel). Edits happen in the view-bill page.
	let { receipt, readonly = false }: { receipt: any; readonly?: boolean } = $props();
	const items = $derived(receipt.items ?? []);
	const s = $derived(slipLines(receipt));
	// Hero: the first time a bill is opened in this visit, it prints out:
	// the paper unrolls from the torn edge, the lines tick in one by one
	// (capped), the rules draw, the total counts up, the worked-out tags pop.
	const print = firstTime('slip:' + untrack(() => receipt.id));
	const totalValue = $derived(Number(s.printed ?? receipt.total) || 0);
	const lastStep = $derived(Math.min(items.length, 10) + Math.min(s.lines.length, 6));
	const r = (n: number | null | undefined) => (n == null ? '' : (n < 0 ? '-' : '') + '₹' + M.formatGrouped(Math.abs(Number(n))));
	/** 2, 0.486, 1.098: whole counts plain, weights to three places at most. */
	const qtyText = (q: number) => (Number.isInteger(q) ? String(q) : String(Math.round(q * 1000) / 1000));
	function balance() {
		store.write(['receipt-balance', receipt.id]);
		store.toast('Filling in what the bill is missing…');
	}
</script>

<div class="slip" class:print style="--n: {lastStep}">
	<div class="head">
		<b class="shop">{receipt.merchant || 'Bill'}</b>
		<span class="meta">
			{[receipt.date ? M.formatDate(receipt.date) : '', receipt.time ? M.formatClock(receipt.time) : '', receipt.platform || '', receipt.invoiceNo ? 'Bill ' + receipt.invoiceNo : '']
				.filter(Boolean)
				.join(' · ')}
		</span>
	</div>
	<div class="rule"></div>
	<div class="rows">
		{#each items as it, i (i)}
			{@const q = Number(it.qty)}
			{@const rate = it.rate != null ? Number(it.rate) : q ? (Number(it.amount) || 0) / q : null}
			<span class="d" style="--i: {Math.min(i, 10)}">
				<span class="name">{it.description || it.name || 'Item'}</span>
				{#if q && q !== 1 && rate != null}<span class="qty">{qtyText(q)} × {r(rate)}</span>{/if}
			</span>
			<span class="a" style="--i: {Math.min(i, 10)}">{r(it.amount)}</span>
		{/each}
	</div>
	{#if s.lines.length}
		<div class="rule thin"></div>
		<div class="rows extra">
			{#each s.lines as l, i (i)}
				<span class="d" class:sub={l.kind === 'sub'} style="--i: {Math.min(items.length, 10) + Math.min(i, 6)}">
					{l.label}{#if l.workedOut}<span class="wo" title="Worked out by pennywise so the bill adds up">worked out</span>{/if}
				</span>
				<span class="a" class:off={!!l.note} style="--i: {Math.min(items.length, 10) + Math.min(i, 6)}">{l.note === 'free' ? 'free' : r(l.amount)}{#if l.note && l.note !== 'free'}<small>{' ' + l.note}</small>{/if}</span>
			{/each}
		</div>
	{/if}
	<div class="rule"></div>
	<div class="rows total">
		<span class="d">Total</span>
		{#if print}<span class="a" use:countUp={{ value: totalValue, format: r }}></span>{:else}<span class="a">{r(s.printed ?? receipt.total)}</span>{/if}
	</div>
	{#if receipt.paymentMethod || receipt.saved}
		<p class="foot">
			{#if receipt.paymentMethod}Paid by {receipt.paymentMethod}{/if}{#if receipt.paymentMethod && receipt.saved} · {/if}{#if receipt.saved}You saved <span class="num">{r(receipt.saved)}</span>{/if}
		</p>
	{/if}
	{#if s.taxDoubtful}
		<p class="doubt">These tax lines look wrong as read. Check them against the bill.</p>
	{/if}
	{#if !s.ok && s.gap != null}
		<div class="gap">
			<span>{s.empty ? 'No items on this bill yet' : s.gap > 0 ? `${r(s.gap)} is not on the bill lines` : `The lines add up to ${r(-s.gap)} more than was paid`}</span>
			{#if !readonly}<button type="button" class="fix" onclick={(e) => { e.preventDefault(); e.stopPropagation(); balance(); }}>Make it add up</button>{/if}
		</div>
	{/if}
</div>

<style>
	/* A paper bill: torn top edge, the shop centred, items whose names wrap
	   (never cut off), figures in one right-hand column, a dashed rule and
	   the total. It never grows wider than its container. */
	.slip {
		position: relative;
		min-width: 0;
		max-width: 100%;
		padding: 16px 14px 12px;
		border-radius: 0 0 12px 12px;
		background: var(--raised);
		font-size: 13px;
		display: grid;
		gap: 8px;
		overflow-wrap: anywhere;
	}
	.slip::before {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		top: -5px;
		height: 10px;
		background: radial-gradient(circle at 5px 0, transparent 4px, var(--raised) 4.5px) 0 0 / 10px 10px repeat-x;
	}
	.head {
		display: grid;
		justify-items: center;
		gap: 2px;
		text-align: center;
	}
	.shop {
		font-size: 14px;
		font-weight: 700;
		line-height: 1.3;
	}
	.meta {
		font-size: 12px;
		color: var(--dim-2);
	}
	.rows {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		column-gap: 12px;
		row-gap: 6px;
		align-items: baseline;
	}
	.d {
		min-width: 0;
		line-height: 1.35;
	}
	.name {
		display: block;
	}
	/* Quantity x price under the item name: same font as the name, figures
	   in fixed-width digits, so it lines up with the name above it. */
	.qty {
		display: block;
		margin-top: 1px;
		font-size: 12px;
		font-variant-numeric: tabular-nums;
		letter-spacing: 0;
		color: var(--dim-3);
	}
	.a {
		font-family: var(--mono);
		font-variant-numeric: tabular-nums;
		text-align: right;
		white-space: nowrap;
	}
	.a small {
		font-family: var(--sans);
		font-size: 11px;
		color: var(--dim-3);
	}
	.extra {
		color: var(--dim-1);
		font-size: 12px;
	}
	.d.sub {
		color: var(--dim-2);
	}
	.a.off {
		color: var(--dim-3);
	}
	.wo {
		display: inline-block;
		margin-left: 6px;
		padding: 0 6px;
		border-radius: var(--r-sm);
		background: var(--accent-container);
		color: var(--accent-text);
		font-size: 10px;
		font-weight: 700;
		vertical-align: 1px;
	}
	.rule {
		border-top: 1px dashed rgb(var(--fg-rgb) / 0.3);
	}
	.rule.thin {
		border-top-style: dotted;
		opacity: 0.6;
	}
	.total {
		font-size: 15px;
		font-weight: 700;
	}
	.foot {
		margin: 0;
		text-align: center;
		font-size: 12px;
		color: var(--dim-2);
	}
	.doubt {
		margin: 0;
		font-size: 12px;
		color: var(--pending);
	}
	.gap {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: space-between;
		gap: 6px;
		padding: 6px 8px;
		border-radius: var(--r-sm);
		background: color-mix(in srgb, var(--pending) 14%, transparent);
		font-size: 12px;
	}
	.fix {
		min-height: 40px;
		padding: 0 12px;
		border-radius: var(--r-md);
		background: var(--accent-container);
		color: var(--accent-text);
		font-weight: 700;
		border: 0;
	}
	/* ---- the print (hero) ---- */
	@keyframes unroll {
		from {
			clip-path: inset(-10px 0 100% 0 round 0 0 12px 12px);
		}
		to {
			clip-path: inset(-10px 0 0 0 round 0 0 12px 12px);
		}
	}
	@keyframes tick-in {
		from {
			opacity: 0;
			transform: translateY(-5px);
		}
	}
	@keyframes draw-x {
		from {
			transform: scaleX(0);
		}
	}
	@keyframes tag-pop {
		0% {
			opacity: 0;
			transform: scale(0.5);
		}
		60% {
			opacity: 1;
			transform: scale(1.15);
		}
	}
	.print {
		animation: unroll var(--t-hero) var(--ease-out) both;
	}
	.print .head {
		animation: tick-in var(--t-slow) var(--ease-out) 60ms both;
	}
	.print .rows .d,
	.print .rows .a {
		animation: tick-in 280ms var(--ease-out) both;
		animation-delay: calc(140ms + var(--i, 0) * 34ms);
	}
	.print .rule {
		transform-origin: 0 50%;
		animation: draw-x 420ms var(--ease-out) 120ms both;
	}
	.print .rule + .rows.total .d,
	.print .rule + .rows.total .a {
		animation: tick-in 320ms var(--ease-spring) both;
		animation-delay: calc(180ms + var(--n, 0) * 34ms);
	}
	.print .wo {
		animation: tag-pop 320ms var(--ease-settle) both;
		animation-delay: calc(260ms + var(--n, 0) * 34ms);
	}
	.print .foot,
	.print .gap,
	.print .doubt {
		animation: tick-in 300ms var(--ease-out) both;
		animation-delay: calc(260ms + var(--n, 0) * 34ms);
	}
</style>
