<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Odometer from '#lib/ui/Odometer.svelte';
	import { replay } from '#lib/motion.ts';
	// The transaction list as one virtual list: day headers and rows, only
	// the visible ones in the DOM. With `scroller` it scrolls inside that
	// element (Transactions page); without it, with the page (phone feed).
	import { createVirtualizer, createWindowVirtualizer } from '@tanstack/svelte-virtual';
	import { get } from 'svelte/store';
	import { onMount, untrack } from 'svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import TxnRow from './TxnRow.svelte';
	import TransferRow from './TransferRow.svelte';
	import DotsHint from './DotsHint.svelte';
	import Tip from '#lib/ui/Tip.svelte';
	import { HINT_DOTS, wasSeen } from '#lib/tips.svelte.ts';
	import PendingRow from './PendingRow.svelte';
	import { withPending } from '#lib/pending.ts';
	import Skeleton from '#lib/ui/Skeleton.svelte';

	let { rows: real, scroller, under = 0 }: { rows: any[]; scroller?: HTMLElement; /** Height of what stays at the top of the page above the list. */ under?: number } = $props();
	// Payments Cashew has but the bank data does not yet, on their day (only in the unfiltered list).
	const rows = $derived(
		withPending(real, store.filterCount === 0 && store.picks.length === 0 && !store.filter?.q ? (store.snap?.bankPending ?? []).filter((p: any) => !store.filter.month || String(p.date).startsWith(store.filter.month)) : [], (d: string) => M.dateGroupLabel(d, store.today))
	);

	let listEl = $state<HTMLDivElement>();
	// Motion: when the filter changes, the list settles into its new rows.
	let lastFilterKey = '';
	$effect(() => {
		const k = JSON.stringify(store.filter) + '|' + JSON.stringify(store.picks);
		if (lastFilterKey && k !== lastFilterKey) replay(listEl, 'refilter');
		lastFilterKey = k;
	});
	let margin = $state(0);

	const opts = {
		count: 0,
		estimateSize: () => (store.wide ? 46 : 68),
		overscan: 10,
		getItemKey: (i: number) => rows[i]?.id ?? i
	};
	// One store type for both modes; the two virtualizers share the API used here.
	type V = import('svelte/store').Readable<{
		options: any;
		setOptions: (o: any) => void;
		measureElement: (el: Element | null) => void;
		getTotalSize: () => number;
		getVirtualItems: () => { key: string | number | bigint; index: number; start: number }[];
	}>;
	// The mode is fixed for the life of the list (the page passes a stable scroller).
	// svelte-ignore state_referenced_locally
	const virtualizer = (
		scroller
			? createVirtualizer<HTMLElement, HTMLDivElement>({ ...opts, getScrollElement: () => scroller ?? null })
			: createWindowVirtualizer<HTMLDivElement>(opts)
	) as unknown as V;

	// get(): reading $virtualizer inside this effect would subscribe it to
	// the store that setOptions updates (an endless loop).
	$effect(() => {
		const count = rows.length;
		const scrollMargin = scroller ? 0 : margin;
		const list = rows;
		get(virtualizer).setOptions({ ...get(virtualizer).options, count, scrollMargin, getItemKey: (i: number) => list[i]?.id ?? i });
	});

	// Page-scroll mode: where the list starts. Measured again (at most once a
	// frame) when the page size changes, on scroll and on window resize, so
	// a status line or a panel opening above the list cannot shift the rows
	// (QA R1-2). Setting the same value again is a no-op, and scrollMargin
	// does not change the list's own height, so this cannot loop.
	onMount(() => {
		if (scroller) return;
		let frame = 0;
		const update = () => {
			frame = 0;
			if (!listEl) return;
			const m = Math.round(listEl.getBoundingClientRect().top + window.scrollY);
			if (m !== margin) margin = m;
		};
		const soon = () => {
			if (!frame) frame = requestAnimationFrame(update);
		};
		update();
		const ro = new ResizeObserver(soon);
		ro.observe(document.body);
		if (listEl?.parentElement) ro.observe(listEl.parentElement);
		window.addEventListener('scroll', soon, { passive: true });
		window.addEventListener('resize', soon);
		return () => {
			cancelAnimationFrame(frame);
			ro.disconnect();
			window.removeEventListener('scroll', soon);
			window.removeEventListener('resize', soon);
		};
	});

	// "Open this payment" from a bill, a refund, Home or a review run: the row comes into view and lights up.
	$effect(() => {
		const id = store.jumpId;
		if (!id || !store.snap) return;
		const i = rows.findIndex((r: any) => r.id === id);
		if (i < 0) {
			if (!store.partial) store.jumpId = null; // it is not in this list
			return;
		}
		untrack(() => (store.jumpId = null));
		// After the options above and the open panel are in place.
		const go = () => (get(virtualizer) as any).scrollToIndex(i, { align: scroller ? 'center' : 'start' });
		requestAnimationFrame(() => {
			go();
			setTimeout(() => {
				const el = listEl?.querySelector<HTMLElement>(`[data-id="${CSS.escape(id)}"]`);
				// The rows above have their real heights now.
				if (el) el.scrollIntoView({ block: scroller ? 'center' : 'start' });
				else go();
				replay(el, 'lit');
			}, 120);
		});
	});

	const hintAt = $derived(wasSeen(HINT_DOTS) ? null : rows.find((r: any) => r.isTransfer)?.id);

	/** The day of the topmost row, once its own title has scrolled away: it stays at the top. */
	const pin = $derived.by(() => {
		const v = $virtualizer as any;
		const at = (v.scrollOffset ?? 0) + (scroller ? 0 : under);
		const top = $virtualizer.getVirtualItems().find((x: any) => x.end > at + 24) as any;
		const r = top && rows[top.index];
		if (!r || at <= (scroller ? 0 : v.options.scrollMargin)) return null;
		return r.sectionFirst && top.start >= at ? null : r;
	});

	// TanStack observes each row's size itself once it has measured it.
	function measure(node: HTMLDivElement) {
		get(virtualizer).measureElement(node);
	}

	const money = (n: number, cur: string) =>
		(n < 0 ? '-' : n > 0 ? '+' : '') + M.currencySymbol(cur || 'INR') + M.formatGrouped(Math.abs(n));
</script>

<!-- One box for both: on a page with a gap between its parts, a title of its own beside the list
     pushed the list down, which hid the title again, and so on, many times a second. -->
<div class="whole">
<!-- The day title below is the real one: this copy is for the eye only. -->
{#if pin?.sectionLabel}
	<div class="pin" style="top: {under}px" aria-hidden="true"><div class="day"><span>{pin.sectionLabel}</span>{#if Math.round(pin.sectionTotal * 100) !== 0}<span class="num">{money(pin.sectionTotal, pin.sectionCurrency)}</span>{/if}</div></div>
{/if}
<div class="list" class:ready={!!store.snap} bind:this={listEl} style="height: {$virtualizer.getTotalSize()}px">
	{#each $virtualizer.getVirtualItems() as item (item.key)}
		{@const r = rows[item.index]}
		{#if r}
			<div
				class="item"
				data-index={item.index}
				use:measure
				style="transform: translateY({item.start - (scroller ? 0 : $virtualizer.options.scrollMargin)}px)"
			>
				{#if r.sectionFirst}
					<div class="day">
						<span>{r.sectionLabel}</span>
						{#if Math.round(r.sectionTotal * 100) !== 0}<span class="num"><Odometer value={r.sectionTotal} currency={r.sectionCurrency} signed /></span>{/if}
					</div>
				{/if}
				{#if r.isPending}<PendingRow p={r} />{:else if r.isTransfer}<TransferRow x={r} />{#if r.id === hintAt}<DotsHint />{/if}{:else}<TxnRow t={r} />{/if}
			</div>
		{/if}
	{/each}
</div>
</div>

{#if !store.snap}
	<div class="late"><Tip /></div>
	<Skeleton kind="rows" rows={10} />
{:else if store.partial}
	<p class="empty">Loading older payments…</p>
{/if}
{#if store.snap && !store.loading && rows.length === 0 && !store.partial}
	{#if store.transactions.length === 0}
		<div class="none"><EmptyState title="No payments yet" text="They come from your bank, or from a statement file that you import."><Button kind="main" href="/accounts">Go to Accounts</Button></EmptyState></div>
	{:else if store.oneMonth && !store.filterCount && !store.filter.q}
		<div class="none"><EmptyState title="{store.filter.month > store.today.slice(0, 7) ? 'Nothing yet' : 'No payments'} in {M.monthLabel(store.filter.month)}" text={store.filter.month > store.today.slice(0, 7) ? 'Its payments show here when your bank has them.' : 'Pick another month above.'} /></div>
	{:else}
		<div class="none"><EmptyState title="No payment fits" text="Change or clear the filters to see more."><Button onclick={() => store.clearFilters()}>Clear the filters</Button></EmptyState></div>
	{/if}
{/if}

<style>
	/* Only when the list takes its time. */
	.late { opacity: 0; animation: late 200ms 1200ms forwards; }
	@keyframes late { to { opacity: 1; } }
	.list {
		position: relative;
		width: 100%;
	}
	.item {
		position: absolute;
		top: 0;
		left: 0;
		width: 100%;
		padding-bottom: 2px;
	}
	.day {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding: 14px 9px 4px;
		font-size: 12px;
		font-weight: 650;
		color: var(--dim-2);
	}
	/* No height of its own: the rows do not move when it comes. */
	.pin { position: sticky; z-index: var(--z-sticky); height: 0; }
	.pin .day { padding: 7px 9px; background: var(--bg); box-shadow: 0 1px 0 var(--sep); }
	:global(.scroll) > .whole > .pin .day { background: var(--surface); }
	.empty {
		margin: 0;
		padding: 32px 12px;
		text-align: center;
		color: var(--dim-2);
	}
.list { opacity: 0; transform: translateY(6px); transition: opacity 320ms var(--ease-out), transform 320ms var(--ease-out); }
	.list.ready { opacity: 1; transform: none; }
	@media (prefers-reduced-motion: reduce) { .list { transition: none; transform: none; } }
	.none { padding: 0 16px; }
	@media (max-width: 899px) { .none { padding: 0; } }
</style>
