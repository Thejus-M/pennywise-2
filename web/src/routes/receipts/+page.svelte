<script lang="ts">
	// Receipts (shop bills): add a photo, find a bill, peek at it in the list,
	// or open it over the whole screen (receipts/BillViewer) to read, edit, link
	// and split it.
	import { onMount, untrack } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { api } from '#lib/api.ts';
	import { press, swipeRow, collapse, fadeQuick } from '#lib/motion.ts';
	import { portal } from '#lib/portal.ts';
	import Header from '#lib/sections/Header.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Sheet from '#lib/split/Sheet.svelte';
	import BillMachine from '#lib/receipts/BillMachine.svelte';
	import ReceiptRow from '#lib/receipts/ReceiptRow.svelte';
	import ReceiptPeek from '#lib/receipts/ReceiptPeek.svelte';
	import ReceiptFilters from '#lib/receipts/ReceiptFilters.svelte';
	import SameOrder from '#lib/receipts/SameOrder.svelte';
	import { deliveryOf } from '#lib/receipts/delivery.ts';
	import { inFilter, matches, type Filter, type Row } from '#lib/receipts/bill-list.ts';

	const PAGE = 60;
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
	const counts = $derived(Object.fromEntries((['link', 'arriving', 'owed', 'nocat', 'all', 'linked', 'cash', 'ignored'] as Filter[]).map((f) => [f, rows.filter((x) => inFilter(x, f)).length])) as Record<Filter, number>);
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
		const photos = files.filter((f) => f.type.startsWith('image/'));
		if (photos.length) await store.uploadReceipts(photos);
		else if (files.length) store.toast('Only photos of bills can be added here.', 'debit');
		if (fileEl) fileEl.value = '';
	}
	const pick = () => fileEl?.click();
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
	const scanLines = $derived(store.jobLines['scan'] ?? []);
	// Hidden by its close button; a new scan shows it again.
	let machineHidden = $state(false);
	$effect(() => {
		if (store.scanning) machineHidden = false;
	});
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
		all: 'No bills yet.',
		linked: 'No bill is linked yet.',
		cash: 'No bill is marked as paid in cash.',
		ignored: 'Nothing is marked as not a bill.'
	};
</script>

<svelte:head><title>Receipts · pennywise</title></svelte:head>
<svelte:window onkeydown={keys} onscroll={() => (photo = null)} ondragover={over} ondragleave={(e) => { if (!e.relatedTarget) dropping = false; }} ondrop={drop} />

<main class="page" class:wide={store.wide}>
	{#if !store.wide}<Header back />{/if}
	<header class="top">
		<h1>Receipts</h1>
		<input bind:this={fileEl} type="file" accept="image/*" multiple hidden onchange={(e) => add([...(e.currentTarget.files ?? [])])} />
		<button class="btn primary" use:press onclick={pick}><Icon name="camera" size={18} /> Add a bill</button>
	</header>

	{#if store.scanning || (scanLines.length && !machineHidden)}
		<BillMachine lines={scanLines} scanning={store.scanning} onclose={() => (machineHidden = true)} />
	{:else if reader && !reader.reader}
		<p class="note">Photos are saved, but the receipt reader is not set up on this PC, so nothing is read yet. You can still link a bill by hand.</p>
	{/if}

	{#if store.snap && !store.receipts.length}
		<section class="first">
			<Icon name="receipt" size={40} />
			<p>Take a photo of a shop bill. Pennywise reads it and finds the payment it was for.</p>
			<button class="btn primary" use:press onclick={pick}><Icon name="camera" size={18} /> Add a bill photo</button>
		</section>
	{:else}
		<SameOrder onopen={(id) => store.openViewer(id)} />
		<ReceiptFilters bind:this={filters} bind:filter bind:q {counts} wide={store.wide} />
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
					{#if store.snap}<li class="empty">{q.trim() ? `No bill matches “${q.trim()}”.` : nothing[filter]}{#if q.trim()}<button class="btn" onclick={() => (q = '')}>Clear the search</button>{:else if filter !== 'all'}<button class="btn" onclick={() => (filter = 'all')}>Show all bills</button>{/if}</li>{/if}
				{/each}
			</ul>
			{#if list.length > shown.length}
				<button class="btn more" onclick={() => (most += PAGE)}><Icon name="down" size={16} /> Show {Math.min(PAGE, list.length - shown.length)} more of {list.length - shown.length}</button>
			{/if}
		</section>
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
	.page { width: min(100%, 560px); margin: 0 auto; padding: 12px 12px 48px; display: grid; gap: 12px; }
	@media (min-width: 600px) { .page:not(.wide) { max-width: 860px; width: 100%; padding-inline: 20px; } }
	.page > :global(*) { min-width: 0; }
	.page.wide { width: 100%; max-width: var(--page-max); padding: var(--s-4) 28px var(--s-8); }
	.top { display: flex; align-items: center; justify-content: space-between; gap: 12px; }
	h1 { margin: 0; font-size: var(--t-xl); }
	.btn { display: inline-flex; align-items: center; justify-content: center; gap: 8px; min-height: 40px; padding: 0 16px; border-radius: var(--r-md); font-size: 14px; font-weight: 700; background: var(--chip); }
	.btn:hover { background: var(--chip-hover); }
	.btn.primary { background: var(--accent-container); color: var(--accent-text); }
	.btn.primary:hover { background: var(--chip-active-hover); }
	.note { margin: 0; font-size: 13px; color: var(--dim-2); }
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
	.empty { display: grid; justify-items: center; gap: 14px; padding: 36px 16px; color: var(--dim-2); font-size: 14px; text-align: center; }
	.more { margin: 8px auto 4px; display: flex; }
	.ghost { display: flex; align-items: center; gap: 12px; min-height: 60px; padding: 6px 8px; }
	.ghost i { width: 44px; height: 44px; border-radius: var(--r-sm); background: var(--raised); }
	.ghost span { width: 45%; height: 14px; border-radius: 6px; background: var(--raised); }
	.float { position: fixed; z-index: 45; overflow: hidden; border-radius: var(--r-md); background: var(--sunken); box-shadow: var(--elev), 0 0 0 1px var(--border-normal); pointer-events: none; }
	.float img { display: block; width: 100%; }
	.drop { position: fixed; inset: 12px; z-index: 95; display: grid; place-items: center; border: 2px dashed var(--accent); border-radius: var(--r-xl); background: var(--scrim); pointer-events: none; }
	.drop span { display: inline-flex; align-items: center; gap: 10px; padding: 14px 22px; border-radius: var(--r-lg); background: var(--raised); font-size: 16px; font-weight: 700; }
</style>
