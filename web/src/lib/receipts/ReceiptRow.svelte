<script lang="ts">
	// One bill in the list. Laptop: a table row with a lot to read, the photo
	// floating beside the thumb on hover. Phone: thumb, shop, one line, total.
	// The row opens the bill; the thumb and the chevron only peek.
	import { store, M } from '#lib/store.svelte.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import AccountMark from '#lib/ui/AccountMark.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import { personInitials, splitColor } from '#lib/split/maths.ts';
	import type { Delivery } from './delivery.ts';
	import { kindLine, kindOf, kindTitle } from './kinds.ts';
	import { looks } from '#lib/read/looks.svelte.ts';
	import { factsOf, lookWords } from './first-look.ts';
	import { billCategory, billPeople, stateMark, taxTotal } from './bill-list.ts';

	let {
		r,
		txn,
		wide,
		open,
		d = null,
		verb = 'Open',
		onopen,
		onpeek,
		onphoto
	}: {
		r: any;
		txn: any;
		wide: boolean;
		/** The bill is unfolded under the row. */
		open: boolean;
		/** The order of this bill, while it is on its way. */
		d?: Delivery | null;
		/** What a click on the row does, in a word. */
		verb?: string;
		onopen: () => void;
		/** Left out in a picker, where the whole row is one button. */
		onpeek?: () => void;
		/** Laptop: the photo to float beside the thumb; null hides it. */
		onphoto?: (at: DOMRect | null) => void;
	} = $props();

	const mark = $derived(stateMark(r));
	/** What this device saw on it, until the server has read it. */
	const look = $derived(r.scanning || r.readState === 'failed' ? looks.at[r.id] : undefined);
	const seen = $derived(look ? (look.state === 'done' ? [factsOf(look.first), 'first look'].filter(Boolean).join(' · ') : look.state === 'none' && !wide ? look.why : lookWords(look).text) : '');
	const photos = $derived(1 + (r.pages?.length ?? 0));
	const coming = $derived(d?.state === 'waiting' ? (d.ask ? 'Received it?' : `By ${M.formatDate(d.dueOn)}`) : '');
	const cat = $derived(billCategory(r, txn));
	const people = $derived(billPeople(r, txn));
	const owed = $derived(Number(txn?.split?.owed) || 0);
	const tax = $derived(taxTotal(r));
	const items = $derived<any[]>(r.items ?? []);
	const payee = $derived(txn ? M.transactionDisplayName(txn, store.merchantNames) : '');
	const name = $derived(kindTitle(r) || payee || look?.first?.shop || (r.scanning ? 'New photo' : r.readState === 'failed' ? 'Unread bill' : 'Bill'));
	const hasPhoto = $derived(!!(r.thumbPath || r.storedPath));
	const kind = $derived(kindOf(r));
	const rs = (n: number) => '₹' + M.formatGrouped(Math.abs(Number(n) || 0));
	const names = $derived(kindLine(r) || items.map((i) => i.description).filter(Boolean).join(', '));
	const count = $derived(items.length ? `${items.length} item${items.length === 1 ? '' : 's'}` : '');
	/** What was paid, when it is not the bill's total. */
	const paid = $derived(txn && r.total != null && Math.abs(Math.abs(txn.amount) - r.total) >= 0.5 ? Math.abs(txn.amount) : null);

	let thumb = $state<HTMLElement>();
	let wait: ReturnType<typeof setTimeout> | undefined;
	function over(e: PointerEvent) {
		if (e.pointerType !== 'mouse' || !hasPhoto) return;
		clearTimeout(wait);
		wait = setTimeout(() => thumb && onphoto?.(thumb.getBoundingClientRect()), 140);
	}
	function out() {
		clearTimeout(wait);
		onphoto?.(null);
	}
	$effect(() => () => clearTimeout(wait));
	function keys(e: KeyboardEvent) {
		if (e.key === ' ' && onpeek) {
			e.preventDefault();
			onpeek();
		} else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			const all = [...document.querySelectorAll<HTMLElement>('[data-bill-row]')];
			const next = all[all.indexOf(e.currentTarget as HTMLElement) + (e.key === 'ArrowDown' ? 1 : -1)];
			if (!next) return;
			e.preventDefault();
			next.focus();
			next.scrollIntoView({ block: 'nearest' });
		}
	}
</script>

{#snippet pic(size: number)}
	{#if hasPhoto}
		<img src={store.posterUrl(r) || store.smallPhotoUrl(r.id)} alt="" loading="lazy" style="width:{size}px;height:{size}px" />
		{#if cat.category && !wide}<i class="badge"><CatAvatar category={cat.category} sub={cat.subcategory} amount={-1} size={20} badge={false} /></i>{/if}
	{:else}
		<CatAvatar category={cat.category} sub={cat.subcategory} amount={-1} {size} />
	{/if}
{/snippet}

<div class="row" class:wide class:open>
	{#if wide}
		<button type="button" class="chev" aria-label={open ? 'Fold the bill' : 'Peek at the bill'} title={open ? 'Fold' : 'Peek at the bill (Space)'} aria-expanded={open} onclick={onpeek}><Icon name="right" size={16} /></button>
	{/if}
	<!-- The thumb only peeks: the same bill opens with the row's own button. -->
	{#if hasPhoto && onpeek}
		<button type="button" class="thumb" bind:this={thumb} aria-label="Peek at the photo of {name}" onpointerenter={over} onpointerleave={out} onfocus={() => { if (wide && thumb?.matches(':focus-visible')) onphoto?.(thumb.getBoundingClientRect()); }} onblur={out} onclick={() => { out(); onpeek(); }}>{@render pic(wide ? 40 : 46)}</button>
	{:else}<span class="thumb">{@render pic(wide ? 40 : 46)}</span>{/if}

	<button type="button" class="main" data-bill-row aria-label="{verb} the bill from {name}{r.date ? ', ' + M.formatDate(r.date) : ''}{r.total != null ? ', ' + rs(r.total) : ''}, {mark.label}{photos > 1 ? `, ${photos} photos` : ''}{coming ? `, delivery: ${coming}` : ''}" onclick={onopen} onkeydown={keys}>
		<span class="name">{name}</span>
		{#if wide}<span class="sub">{@render extras()}{names || seen || (r.scanning ? 'The photo is being read' : r.readState === 'failed' ? 'The photo could not be read. Open it to type the bill': '')}</span>
		{:else}<span class="sub">{@render extras()}{[r.date && !seen ? M.formatDate(r.date) : '', owed ? `${rs(owed)} owed` : '', kind.id === 'bill' ? count : kindLine(r), seen].filter(Boolean).join(' · ')}</span>{/if}
	</button>

	{#if wide}
		<span class="c date">{r.date ? M.formatDate(r.date) : ''}</span>
		<span class="c cat">{#if cat.category}<CatAvatar category={cat.category} sub={cat.subcategory} amount={-1} size={24} badge={false} /><span class="t" class:soft={cat.by === 'suggested'} title={cat.by === 'suggested' ? 'Suggested by the reader' : undefined}>{cat.subcategory || cat.category}</span>{/if}</span>
		<span class="c pay">{#if txn}<span class="two"><span class="t"><AccountMark card={txn.accountType === 'credit'} bank={txn.bank} last4={txn.last4} network={M.cardNetwork(txn, store.cardOverviews)} /></span>{#if paid != null}<span class="t soft">paid {rs(paid)}</span>{/if}</span>{:else if r.state === 'cash'}<Icon name="cash" size={16} /><span class="t">Cash</span>{/if}</span>
		<span class="c who">{#if people.length}<span class="fan">{#each people.slice(0, 3) as p (p)}<i style="--c: {splitColor(p, ['You', ...people])}" title={p}>{personInitials(p)}</i>{/each}</span>{#if owed}<span class="t num owed">{rs(owed)} owed</span>{:else if txn}<span class="t soft">settled</span>{/if}{/if}</span>
		<span class="c gst num">{tax ? rs(tax) : ''}</span>
	{/if}
	<span class="right">
		<span class="total num">{r.total != null ? rs(r.total) : txn && kind.id === 'petrol' ? rs(txn.amount) : ''}</span>
		{#if !wide}{@render state()}{/if}
	</span>
	{#if wide}<span class="c st">{@render state()}</span>{/if}
</div>

{#snippet extras()}
	{#if kind.id !== 'bill'}<span class="kind"><Icon name={kind.icon} size={14} /></span>{/if}{#if coming}<span class="coming" class:ask={d?.ask}><Icon name="truck" size={14} />{coming}</span>{' · '}{/if}{#if photos > 1}{photos} photos{' · '}{/if}
{/snippet}

{#snippet state()}
	<span class="state {mark.tone}"><Icon name={mark.icon as any} size={12} />{mark.label}</span>
{/snippet}

<style>
	.row { position: relative; display: flex; align-items: center; gap: 12px; min-height: 64px; padding: 6px 8px; border-radius: var(--r-md); transition: background-color var(--t-fast) var(--ease-out); }
	.row.wide { display: grid; grid-template-columns: var(--cols); gap: 14px; min-height: 56px; padding: 6px 12px 6px 4px; }
	.row { background: var(--surface); }
	.row.open { background: color-mix(in srgb, var(--fg) 4%, var(--surface)); }
	@media (hover: hover) { .row:hover { background: color-mix(in srgb, var(--fg) 6%, var(--surface)); } }
	.row:has(.main:focus-visible) { outline: 2px solid var(--focus); outline-offset: -2px; }
	/* The row's own button covers it; the chevron and the thumb sit above. */
	.main { flex: 1; min-width: 0; display: grid; gap: 1px; text-align: left; }
	.main:focus-visible { outline: none; }
	.main::after { content: ''; position: absolute; inset: 0; border-radius: inherit; }
	.chev, button.thumb { z-index: 1; }
	.chev { position: relative; width: 32px; height: 40px; display: grid; place-items: center; border-radius: var(--r-sm); color: var(--dim-3); }
	@media (hover: hover) { .chev:hover { background: var(--fill-hover); color: var(--fg); } }
	.chev :global(svg) { transition: transform var(--t-mid) var(--ease-out); }
	.open .chev :global(svg) { transform: rotate(90deg); }
	.thumb { position: relative; flex: none; display: grid; border-radius: var(--r-sm); }
	.thumb img { display: block; object-fit: cover; object-position: top; border-radius: var(--r-sm); background: var(--sunken); }
	.badge { position: absolute; right: -5px; bottom: -4px; border-radius: 50%; box-shadow: 0 0 0 2px var(--surface); }
	.name { font-size: 14px; font-weight: 650; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.sub { font-size: 13px; color: var(--dim-2); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.kind :global(svg) { display: inline-block; vertical-align: -2px; margin-right: 6px; }
	.coming { font-weight: 600; color: var(--dim-1); }
	.coming.ask { color: var(--pending); }
	.coming :global(svg) { display: inline-block; vertical-align: -2px; margin-right: 4px; }
	.c { min-width: 0; display: flex; align-items: center; gap: 7px; font-size: 13px; color: var(--dim-1); }
	.t { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.two { min-width: 0; display: grid; }
	.soft { color: var(--dim-3); }
	.date { white-space: nowrap; }
	.gst { justify-content: flex-end; }
	.fan { display: flex; flex: none; }
	.fan i { width: 24px; height: 24px; display: grid; place-items: center; border-radius: 50%; font-size: 10px; font-weight: 750; font-style: normal; background: color-mix(in srgb, var(--c) 30%, var(--surface)); color: color-mix(in srgb, var(--c) 70%, var(--fg)); box-shadow: 0 0 0 2px var(--surface); }
	.fan i + i { margin-left: -6px; }
	.owed { color: var(--credit); font-weight: 600; }
	.right { display: grid; justify-items: end; gap: 3px; }
	.total { font-size: 14px; font-weight: 700; white-space: nowrap; }
	.state { display: inline-flex; align-items: center; gap: 4px; padding: 2px 9px 2px 7px; border-radius: var(--r-pill); font-size: 12px; font-weight: 650; white-space: nowrap; color: var(--dim-1); background: var(--chip); }
	.state.accent { color: var(--accent-text); background: var(--accent-container); }
	.state.credit { color: var(--credit); background: none; padding-right: 0; }
	.wide .state.credit { padding-left: 0; }
	.state.debit { color: var(--debit); background: var(--debit-container); }
	.state.pending { color: var(--pending); background: color-mix(in srgb, var(--pending) 14%, transparent); }
	@media (prefers-reduced-motion: reduce) { .chev :global(svg) { transition: none; } }
</style>
