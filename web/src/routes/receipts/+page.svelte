<script lang="ts">
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Button from '#lib/ui/Button.svelte';
	// Receipts (shop bills): add a photo, find a bill, peek at it in the list,
	// or open it over the whole screen (receipts/BillViewer) to read, edit, link
	// and split it.
	import { onMount, untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { api, load, save } from '#lib/api.ts';
	import { swipeRow, collapse, fadeQuick } from '#lib/motion.ts';
	import { portal } from '#lib/portal.ts';
	import { isPdf } from '#lib/pdf.ts';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import BillGrid from '#lib/receipts/BillGrid.svelte';
	import ReceiptRow from '#lib/receipts/ReceiptRow.svelte';
	import ReceiptPeek from '#lib/receipts/ReceiptPeek.svelte';
	import ReceiptFilters from '#lib/receipts/ReceiptFilters.svelte';
	import SameOrder from '#lib/receipts/SameOrder.svelte';
	import { deliveryOf } from '#lib/receipts/delivery.ts';
	import { inFilter, matches, type Filter, type Row } from '#lib/receipts/bill-list.ts';

	const PAGE = 60;
	let grid = $state(load('pw.billgrid') === '1');
	const setGrid = (on: boolean) => { grid = on; peek = null; save('pw.billgrid', on ? '1' : '0'); };
	let filter = $state<Filter>(store.toLink > 0 ? 'link' : 'all');
	// The first filter once the data is in, so a cold load and an in-app visit
	// open the same one (QA R1-18). One the user picked stays.
	let settled = !!store.snap;
	$effect(() => {
		if (settled || !store.snap) return;
		settled = true;
		filter = store.toLink > 0 ? 'link' : 'all';
	});
	let q = $state('');
	let most = $state(PAGE);
	let filters = $state<ReturnType<typeof ReceiptFilters>>();

	const byId = $derived(new Map(store.transactions.map((t: any) => [t.id, t])));
	const rows = $derived<Row[]>(store.receipts.map((r: any) => ({ r, txn: r.transactionId ? (byId.get(r.transactionId) ?? null) : null, d: deliveryOf(store.deliveries, { txnId: r.transactionId, billId: r.id }) })));
	const payee = (t: any) => (t ? M.transactionDisplayName(t, store.merchantNames) : '');
	const counts = $derived(Object.fromEntries((['link', 'arriving', 'owed', 'nocat', 'date', 'all', 'linked', 'cash', 'ignored'] as Filter[]).map((f) => [f, rows.filter((x) => inFilter(x, f)).length])) as Record<Filter, number>);
	// A search looks through every bill, whatever the filter.
	const list = $derived(q.trim() ? rows.filter((x) => matches(x, q, payee(x.txn))) : rows.filter((x) => inFilter(x, filter)));
	const shown = $derived(list.slice(0, most));
	$effect(() => {
		void filter;
		void q;
		untrack(() => {
			most = PAGE;
			peek = null;
		});
	});

	const open = (id: string) => {
		photo = null;
		if (!store.wide) peek = null;
		store.openViewer(id, list.map((x) => x.r.id));
	};
	// A link to one bill (/receipts?id=…) opens it over the list. The address is
	// cleaned first, so Back from the bill lands on the plain list.
	let asked = '';
	$effect(() => {
		const id = page.url.searchParams.get('id') ?? '';
		if (!store.snap || id === asked) return;
		asked = id;
		if (!id) return;
		untrack(async () => {
			await goto('/receipts', { replace: true, reset: false });
			if (store.receipts.some((r: any) => r.id === id)) store.openViewer(id);
			else store.toast('That bill is no longer here.', 'debit');
		});
	});

	// ---- peek: the bill under its row (laptop) or in a sheet (phone); the photo beside the thumb ----
	let peek = $state<string | null>(null);
	const togglePeek = (id: string) => {
		photo = null;
		peek = peek === id ? null : id;
	};
	const peeked = $derived(peek ? (rows.find((x) => x.r.id === peek) ?? null) : null);
	let photo = $state<{ id: string; top: number; left: number } | null>(null);
	const PW = 300;
	const PH = 420;
	function showPhoto(id: string, at: DOMRect | null) {
		photo = at ? { id, top: Math.max(12, Math.min(innerHeight - PH - 12, at.top - 60)), left: at.right + 14 } : null;
	}

	// ---- adding photos ----
	let reader = $state<{ reader: boolean; inbox: string } | null>(null);
	let fileEl = $state<HTMLInputElement>();
	onMount(async () => {
		reader = await api.get<any>('/receipts/reader').catch(() => null);
		if ((reader as any)?.scanning) store.scanning = true;
	});
	async function add(files: File[]) {
		const photos = files.filter((f) => f.type.startsWith('image/') || isPdf(f));
		if (photos.length) await store.uploadReceipts(photos);
		else if (files.length) store.toast('Only photos and PDF files of bills can be added here.', 'debit');
		if (fileEl) fileEl.value = '';
	}
	const pick = () => fileEl?.click();
	/** A photo that waits is only here: its removal asks once more. */
	let sureGone = $state(false);
	let dropping = $state(false);
	function drop(e: DragEvent) {
		if (!e.dataTransfer?.types.includes('Files')) return;
		e.preventDefault();
		dropping = false;
		void add([...e.dataTransfer.files]);
	}
	function over(e: DragEvent) {
		if (!e.dataTransfer?.types.includes('Files')) return;
		e.preventDefault();
		dropping = true;
	}
	/** The oldest first: the reader takes them in that order. */
	const reading = $derived(store.receipts.filter((r: any) => r.scanning).reverse());
	function keys(e: KeyboardEvent) {
		if (e.key !== '/' || e.ctrlKey || e.metaKey || e.altKey || (store.viewerId && !store.viewerMin)) return;
		if ((e.target as HTMLElement)?.closest?.('input,textarea,select')) return;
		e.preventDefault();
		void filters?.search();
	}
	const nothing: Record<Filter, string> = {
		link: 'Every bill is linked to its payment.',
		arriving: 'No order is on its way.',
		owed: 'Nobody owes you for a bill.',
		nocat: 'Every bill has a category.',
		date: 'No bill has two dates.',
		all: 'No bills yet.',
		linked: 'No bill is linked yet.',
		cash: 'No bill is marked as paid in cash.',
		ignored: 'Nothing is marked as not a bill.'
	};
</script>

<svelte:window onkeydown={keys} onscroll={() => (photo = null)} ondragover={over} ondragleave={(e) => { if (!e.relatedTarget) dropping = false; }} ondrop={drop} />

<main class="pw-page page" class:wide={store.wide}>
	<PageHeader title="Receipts">
		{#snippet actions()}<Button kind="main" onclick={pick}><Icon name="camera" size={18} /> Add a bill</Button>{/snippet}
	</PageHeader>
		<input bind:this={fileEl} type="file" accept="image/*,application/pdf" multiple hidden onchange={(e) => add([...(e.currentTarget.files ?? [])])} />

	{#if !reading.length && reader && !reader.reader}
		<p class="note">Photos are saved, but the receipt reader is not set up on this PC, so nothing is read yet. You can still link a bill by hand.</p>
	{/if}

	{#if store.outbox.length}
		{@const bad = store.outbox.filter((x) => x.error)}
		<section class="note waits" aria-label="Photos that wait">
			<Icon name="clock" size={18} />
			<div>
				<b>{store.outbox.length} {store.outbox.length === 1 ? 'photo waits' : 'photos wait'} on this device</b>
				<p>{bad.length ? `The server did not take ${bad.length === 1 ? 'one' : bad.length} of them: ${bad[0].error}` : 'They go to the server by themselves when it answers.'}</p>
			</div>
			{#if bad.length}<Button onclick={() => { if (!sureGone) return void (sureGone = true); sureGone = false; void store.dropWaiting(bad[0].id); }}>{sureGone ? 'Yes, delete the photo' : 'Remove'}</Button>{/if}
			<Button onclick={() => void store.sendOutbox(true)}>Send now</Button>
		</section>
	{/if}
	{#if store.snap && !store.receipts.length && !store.failed.includes('bills')}
		<section class="first">
			<Icon name="receipt" size={40} />
			<p>Take a photo of a shop bill, or add its PDF. Pennywise reads it and finds the payment it was for.</p>
			<Button kind="main" onclick={pick}><Icon name="camera" size={18} /> Add a bill photo</Button>
		</section>
	{:else}
		<SameOrder />
		<ReceiptFilters bind:this={filters} bind:filter bind:q {counts} wide={store.wide} {grid} ongrid={setGrid} />
		{#if grid && shown.length}
			<BillGrid rows={shown} onpick={(id) => (store.wide ? open(id) : togglePeek(id))} />
			{#if list.length > shown.length}<Button onclick={() => (most += PAGE)}>Show {Math.min(PAGE, list.length - shown.length)} more of {list.length - shown.length}</Button>{/if}
		{:else}
		<section class="card list" class:wide={store.wide} aria-label="Bills" aria-busy={!store.snap}>
			{#if store.wide && list.length}
				<div class="heads" aria-hidden="true">
					<span></span><span></span><span>Shop</span><span class="h-date">Date</span><span class="h-cat">Category</span><span class="h-pay">Payment</span><span class="h-who">People</span><span class="h-gst r">GST</span><span class="r">Total</span><span>State</span>
				</div>
			{/if}
			<ul>
				{#if !store.snap}
					{#each Array(6) as _, i (i)}<li class="ghost" aria-hidden="true"><i></i><span></span></li>{/each}
				{/if}
				{#each shown as x (x.r.id)}
					{@const r = x.r}
					<li
						out:collapse
						use:swipeRow={{
							right: r.state === 'unmatched' && !r.scanning ? { label: 'Link', tone: 'ok', run: () => open(r.id) } : undefined,
							left: r.state === 'unmatched' ? { label: 'Not a bill', tone: 'warn', run: () => void store.receiptIgnore(r.id) } : undefined
						}}
					>
						<ReceiptRow {r} txn={x.txn} d={x.d} wide={store.wide} open={store.wide && peek === r.id} onopen={() => open(r.id)} onpeek={() => togglePeek(r.id)} onphoto={(at) => showPhoto(r.id, at)} />
						{#if store.wide && peek === r.id}
							<div transition:collapse={{ duration: 220 }}><ReceiptPeek receipt={r} txn={x.txn} onopen={() => open(r.id)} /></div>
						{/if}
					</li>
				{:else}
					{#if store.snap?.failed?.includes('bills')}<li class="none"><EmptyState error title="Your bills did not load" text="They are still on the server."><Button onclick={() => store.refresh(true)}>Try again</Button></EmptyState></li>
					{:else if store.snap}<li class="none"><EmptyState title={q.trim() ? `No bill matches “${q.trim()}”` : nothing[filter]}>{#if q.trim()}<Button onclick={() => (q = '')}>Clear the search</Button>{:else if filter !== 'all'}<Button onclick={() => (filter = 'all')}>Show all bills</Button>{/if}</EmptyState></li>{/if}
				{/each}
			</ul>
			{#if list.length > shown.length}
				<Button onclick={() => (most += PAGE)}><Icon name="down" size={16} /> Show {Math.min(PAGE, list.length - shown.length)} more of {list.length - shown.length}</Button>
			{/if}
		</section>
		{/if}
	{/if}
</main>

{#if photo && store.wide}
	<div class="float" use:portal style="top: {photo.top}px; left: {photo.left}px; width: {PW}px; max-height: {PH}px" transition:fadeQuick aria-hidden="true"><img src={store.photoUrl(photo.id)} alt="" /></div>
{/if}
{#if peeked && !store.wide}
	<Sheet title={peeked.r.merchant || payee(peeked.txn) || (peeked.r.readState === 'failed' ? 'Unread bill' : 'Bill')} onclose={() => (peek = null)}>
		<ReceiptPeek receipt={peeked.r} txn={peeked.txn} onopen={() => open(peeked.r.id)} />
	</Sheet>
{/if}
{#if dropping}<div class="drop" aria-hidden="true"><span><Icon name="camera" size={22} /> Drop bill photos here</span></div>{/if}

<style>
	.page { gap: 12px; }
	@media (min-width: 600px) { .page:not(.wide) { max-width: 860px; } }
	.page > :global(*) { min-width: 0; }
	.note { margin: 0; font-size: 13px; color: var(--dim-2); }
	.waits { display: flex; flex-wrap: wrap; align-items: center; gap: 10px 12px; padding: 12px 14px; border-radius: var(--radius-card); background: var(--surface); }
	.waits > div { flex: 1 1 200px; }
	.waits b { color: var(--fg); font-size: 14px; }
	.waits p { margin: 2px 0 0; }
	.first { display: grid; justify-items: center; gap: 16px; padding: 56px 24px; text-align: center; color: var(--dim-2); }
	.first p { margin: 0; max-width: 34ch; font-size: 15px; color: var(--fg); }

	.list { padding: 6px; }
	/* The columns of the table: every row and the heads use the same ones. Each step below starts before the fixed widths, gaps and padding stop fitting. */
	.list.wide {
		container-type: inline-size;
		--cols: 32px 40px minmax(180px, 1fr) 82px 150px 160px 140px 74px 104px 104px;
	}
	.heads { display: grid; grid-template-columns: var(--cols); gap: 14px; padding: 8px 12px 6px 4px; font-size: 12px; font-weight: 600; color: var(--dim-3); border-bottom: 1px solid var(--sep); margin-bottom: 4px; }
	.heads .r { text-align: right; }
	ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 1px; }
	li { min-width: 0; }
	@container (max-width: 1220px) {
		.heads, .list :global(li > .row.wide) { --cols: 32px 40px minmax(160px, 1fr) 82px 132px 140px 150px 104px 104px; }
		.h-gst, .list :global(li > .row > .gst) { display: none; }
	}
	@container (max-width: 1085px) {
		.heads, .list :global(li > .row.wide) { --cols: 32px 40px minmax(150px, 1fr) 76px 130px 120px 104px 104px; }
		.h-who, .list :global(li > .row > .who) { display: none; }
	}
	@container (max-width: 885px) {
		.heads, .list :global(li > .row.wide) { --cols: 32px 40px minmax(140px, 1fr) 76px 120px 104px 104px; }
		.h-pay, .list :global(li > .row > .pay) { display: none; }
	}
	.none { padding: 0 16px; }
	.ghost { display: flex; align-items: center; gap: 12px; min-height: 60px; padding: 6px 8px; }
	.ghost i { width: 44px; height: 44px; border-radius: var(--r-sm); background: var(--raised); }
	.ghost span { width: 45%; height: 14px; border-radius: 6px; background: var(--raised); }
	.float { position: fixed; z-index: 45; overflow: hidden; border-radius: var(--r-md); background: var(--sunken); box-shadow: var(--elev), 0 0 0 1px var(--border-normal); pointer-events: none; }
	.float img { display: block; width: 100%; }
	.drop { position: fixed; inset: 12px; z-index: 95; display: grid; place-items: center; border: 2px dashed var(--accent); border-radius: var(--r-xl); background: var(--scrim); pointer-events: none; }
	.drop span { display: inline-flex; align-items: center; gap: 10px; padding: 14px 22px; border-radius: var(--r-lg); background: var(--raised); font-size: 16px; font-weight: 700; }
</style>
