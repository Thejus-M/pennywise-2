<script lang="ts">
	// Receipts (shop bills): add a photo, see what was read, and link each
	// one to the payment it was for. Big screens: list | viewer.
	import { onMount } from 'svelte';
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { api } from '#lib/api.ts';
	import { press, swipeRow, collapse, glide } from '#lib/motion.ts';
	import Header from '#lib/sections/Header.svelte';
	import ReceiptView from '#lib/receipts/ReceiptView.svelte';
	import BillMachine from '#lib/receipts/BillMachine.svelte';
	import WaitingPhotos from '#lib/receipts/WaitingPhotos.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';

	type Tab = 'unmatched' | 'linked' | 'cash' | 'ignored' | 'all';
	let tab = $state<Tab>(store.toLink > 0 ? 'unmatched' : 'all');
	// The first tab once the data is in, so a cold load and an in-app visit
	// open the same tab (QA R1-18). A tab the user picked stays.
	let tabSettled = !!store.snap;
	$effect(() => {
		if (tabSettled || !store.snap) return;
		tabSettled = true;
		tab = store.toLink > 0 ? 'unmatched' : 'all';
	});
	const tabs: [Tab, string][] = [
		['unmatched', 'To link'],
		['linked', 'Linked'],
		['cash', 'Cash'],
		['ignored', 'Not bills'],
		['all', 'All']
	];
	const count = (t: Tab) => (t === 'all' ? store.receipts.length : store.receipts.filter((r: any) => r.state === t).length);
	const list = $derived(tab === 'all' ? store.receipts : store.receipts.filter((r: any) => r.state === tab));
	const selId = $derived(page.url.searchParams.get('id'));
	const sel = $derived(selId ? store.receipts.find((r: any) => r.id === selId) : store.wide ? list[0] : null);
	// Phone: opening a receipt adds a history entry, so Back closes it and
	// stays on Receipts (QA R1-5). Big screens switch in place.
	let pushed = false;
	const open = (id: string | null) => {
		if (!store.wide && id && !selId) {
			pushed = true;
			return goto(`/receipts?id=${id}`);
		}
		if (!store.wide && !id && pushed) {
			pushed = false;
			history.back();
			return;
		}
		return goto(id ? `/receipts?id=${id}` : '/receipts', { replaceState: true });
	};

	let reader = $state<{ reader: boolean; inbox: string } | null>(null);
	let fileEl = $state<HTMLInputElement>();
	onMount(async () => {
		reader = await api.get<any>('/receipts/reader').catch(() => null);
		if ((reader as any)?.scanning) store.scanning = true;
	});
	async function add(e: Event) {
		const files = [...((e.currentTarget as HTMLInputElement).files ?? [])];
		await store.uploadReceipts(files);
		if (fileEl) fileEl.value = '';
	}
	const scanLines = $derived(store.jobLines['scan'] ?? []);
	// Hidden by its close button; a new scan shows it again.
	let machineHidden = $state(false);
	$effect(() => {
		if (store.scanning) machineHidden = false;
	});
	const r2 = (n: number) => '₹' + M.formatGrouped(Math.abs(Number(n) || 0));
	const txnName = (r: any) => {
		const t = r.transactionId ? store.transactions.find((x: any) => x.id === r.transactionId) : null;
		return t ? M.transactionDisplayName(t, store.merchantNames) : '';
	};
</script>

<svelte:head><title>Receipts · pennywise</title></svelte:head>

<main class="page" class:wide={store.wide}>
	{#if !store.wide}<Header back />{/if}
	<header class="top">
		<div>
			<h1>Receipts</h1>
			<p class="lead">Photos of shop bills. Link each one to the payment it was for.</p>
		</div>
		<div class="add">
			<input bind:this={fileEl} type="file" accept="image/*" multiple hidden onchange={add} />
			<button class="btn primary" use:press onclick={() => fileEl?.click()}>Add receipt</button>
		</div>
	</header>

	<WaitingPhotos />
	{#if store.scanning || (scanLines.length && !machineHidden)}
		<BillMachine lines={scanLines} scanning={store.scanning} onclose={() => (machineHidden = true)} />
	{:else if reader && !reader.reader}
		<p class="note">Photos are saved, but the receipt reader is not set up on this PC, so nothing is read yet. You can still link a receipt by hand.</p>
	{/if}

	<nav class="tabs" aria-label="Receipt groups" use:glide={{ active: "button.on", bg: "var(--accent-container)", radius: "var(--r-md)" }}>
		{#each tabs as [t, label] (t)}
			<button class:on={tab === t} use:press onclick={() => { tabSettled = true; tab = t; }}>{label} <span class="n">{count(t)}</span></button>
		{/each}
	</nav>

	<div class="split" class:open={!!sel}>
		<section class="card list" aria-label="Receipts">
			{#if list.length === 0}
				<p class="empty">{tab === 'unmatched' ? 'Every receipt is linked.' : 'No receipts here.'}</p>
			{:else}
				<ul>
					{#each list as r (r.id)}
						<li out:collapse use:swipeRow={{ right: r.state !== 'linked' ? { label: 'Link', tone: 'ok', run: () => open(r.id) } : undefined, left: r.state === 'linked' ? undefined : { label: 'Not a bill', tone: 'warn', run: () => { store.receiptIgnore(r.id); store.toast('Marked as not a bill.', '', undefined, 'ignore', () => store.unlinkReceipt(r.id)); } } }}>
							<button class:current={sel?.id === r.id} onclick={() => open(r.id)}>
								{#if r.thumbPath || r.storedPath}
									<img class="thumb" src={store.photoUrl(r.id)} alt="" loading="lazy" onload={(e) => (e.currentTarget as HTMLImageElement).classList.add("loaded")} />
								{:else}
									<CatAvatar category={r.category?.category} amount={-1} size={40} />
								{/if}
								<span class="info">
									<span class="name">{r.merchant || txnName(r) || 'Receipt'}</span>
									<span class="sub">{r.date ? M.formatDate(r.date) : 'No date'}{r.state === 'linked' && txnName(r) ? ' · ' + txnName(r) : ''}{r.needsReview ? ' · check' : ''}</span>
								</span>
								<span class="right">
									<span class="num">{r2(r.total)}</span>
									<span class="st s-{r.state}">{({ unmatched: 'to link', linked: 'linked', cash: 'cash', ignored: 'not a bill' } as Record<string, string>)[r.state] ?? r.state}</span>
								</span>
							</button>
						</li>
					{/each}
				</ul>
			{/if}
		</section>
		{#if sel}
			<section class="card viewer" aria-label="Receipt">
				{#key sel.id}
					<ReceiptView receipt={sel} onclose={store.wide ? undefined : () => open(null)} />
				{/key}
			</section>
		{/if}
	</div>
</main>

<style>
	.page {
		width: min(100%, 560px);
		margin: 0 auto;
		padding: 12px 12px 48px;
		display: grid;
		gap: 12px;
	}
	.page.wide {
		width: 100%;
		max-width: var(--page-max);
		padding: var(--s-4) 28px var(--s-8);
	}
	.top {
		display: flex;
		align-items: flex-end;
		justify-content: space-between;
		gap: 12px;
	}
	h1 {
		margin: 0;
		font-size: var(--t-xl);
	}
	.lead {
		margin: 2px 0 0;
		font-size: 13px;
		color: var(--dim-2);
	}
	.btn {
		min-height: 40px;
		padding: 0 16px;
		border-radius: var(--r-md);
		font-size: 14px;
		font-weight: 700;
		background: var(--chip);
	}
	.btn.primary {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.scan {
		display: flex;
		align-items: center;
		gap: 10px;
		padding: 8px 12px;
		border-radius: var(--r-md);
		background: var(--accent-container);
		color: var(--accent-text);
		font-size: 13px;
	}
	.msg {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.spinner {
		width: 14px;
		height: 14px;
		border-radius: 50%;
		border: 2px solid currentColor;
		border-right-color: transparent;
		animation: spin 800ms linear infinite;
		flex: none;
	}
	@keyframes spin {
		to {
			transform: rotate(1turn);
		}
	}
	.note {
		margin: 0;
		font-size: 13px;
		color: var(--dim-2);
	}
	.tabs {
		display: flex;
		gap: 4px;
		flex-wrap: wrap;
	}
	.tabs button {
		height: 32px;
		padding: 0 12px;
		border-radius: var(--r-md);
		font-size: 13px;
		font-weight: 600;
		color: var(--dim-1);
		background: var(--chip);
		position: relative;
	}
	/* Phone: one row that scrolls sideways, 44 px targets (QA R1-18, R1-9). */
	.page:not(.wide) .tabs {
		flex-wrap: nowrap;
		overflow-x: auto;
		scrollbar-width: none;
	}
	.page:not(.wide) .tabs button {
		flex: none;
		height: 44px;
	}
	.tabs button.on {
		background: transparent;
		color: var(--accent-text);
	}
	.n {
		margin-left: 4px;
		opacity: 0.75;
	}
	.split {
		display: grid;
		gap: var(--s-3);
		align-items: start;
	}
	.page.wide .split {
		grid-template-columns: minmax(0, 420px) minmax(0, 1fr);
	}
	.page:not(.wide) .split.open .list {
		display: none;
	}
	.viewer {
		position: sticky;
		top: 12px;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 2px;
	}
	li button {
		width: 100%;
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 6px 8px;
		border-radius: var(--r-md);
		text-align: left;
		transition: background-color var(--t-fast) var(--ease-out);
	}
	@media (hover: hover) {
		li button:hover {
			background: var(--fill-hover);
		}
	}
	li button.current {
		background: var(--row-selected);
	}
	.thumb {
		width: 40px;
		height: 40px;
		border-radius: var(--r-sm);
		object-fit: cover;
		flex: none;
		background: var(--sunken);
	}
	.info {
		flex: 1;
		min-width: 0;
		display: grid;
	}
	.name {
		font-size: 14px;
		font-weight: 600;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sub {
		font-size: 12px;
		color: var(--dim-2);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.right {
		display: grid;
		justify-items: end;
		gap: 2px;
		font-size: 13px;
		font-weight: 700;
	}
	.st {
		font-size: 11px;
		font-weight: 700;
		padding: 1px 7px;
		border-radius: var(--r-sm);
		background: var(--chip);
		color: var(--dim-1);
	}
	.s-unmatched {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.s-linked {
		background: var(--credit-container);
		color: var(--credit);
	}
	.empty {
		margin: 8px;
		color: var(--dim-2);
		font-size: 14px;
	}
	/* Thumbnails fade and sharpen in as they arrive. */
	.thumb {
		opacity: 0;
		filter: blur(6px);
		transform: scale(1.03);
		transition:
			opacity var(--t-xslow) var(--ease-out),
			filter var(--t-xslow) var(--ease-out),
			transform var(--t-xslow) var(--ease-out);
	}
	.thumb:global(.loaded) {
		opacity: 1;
		filter: none;
		transform: none;
	}
</style>
