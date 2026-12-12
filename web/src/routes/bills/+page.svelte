<!-- Bills (build step 15): photos of shop bills. The server reads each one
     (tesseract and a local vision model; nothing leaves it) and adds it to
     the payment that paid for it, or asks when it is not sure. -->
<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import BillThumb from '#lib/BillThumb.svelte';
	import BillViewer from '#lib/BillViewer.svelte';
	import { addBill, type Bill } from '#lib/bills.ts';
	import { inr } from '#lib/money.ts';
	import { buzz } from '#lib/haptics.ts';
	import { ledger, toast } from '#lib/ledger.svelte.ts';
	import { app } from '#lib/session.svelte.ts';

	let bills = $state<Bill[]>([]);
	let loaded = $state(false);
	let error = $state('');
	let sending = $state(0);
	let open = $state<string | null>(null);

	$effect(() => {
		void ledger.seq;
		if (app.locked) return;
		api<{ bills: Bill[] }>('/views/bills')
			.then((r) => ((bills = r.bills), (loaded = true)))
			.catch((e) => (error = message(e)));
	});

	// Pennywise 1: tabs, search, month groups; on a big screen the open bill
	// stands on the right and the first one opens by itself.
	let tab = $state<'link' | 'linked' | 'all'>('link');
	let q = $state('');
	let wide = $state(false);
	let folded = $state<string[]>([]);
	$effect(() => {
		const m = matchMedia('(min-width: 1100px)');
		wide = m.matches;
		const on = () => (wide = m.matches);
		m.addEventListener('change', on);
		return () => m.removeEventListener('change', on);
	});
	$effect(() => {
		const id = new URLSearchParams(location.search).get('id');
		if (id) open = id;
	});
	const toLink = (b: Bill) => b.state !== 'read' || b.link_state !== 'linked';
	const counts = $derived({ link: bills.filter(toLink).length, linked: bills.filter((b) => !toLink(b)).length, all: bills.length });
	const listed = $derived.by(() => {
		const words = q.trim().toLowerCase();
		return bills
			.filter((b) => (tab === 'all' ? true : tab === 'link' ? toLink(b) : !toLink(b)))
			.filter((b) => !words || `${b.merchant ?? ''} ${b.total_minor != null ? b.total_minor / 100 : ''}`.toLowerCase().includes(words));
	});
	const months = $derived.by(() => {
		const m = new Map<string, Bill[]>();
		for (const b of listed) {
			const k = (b.bill_on ?? b.txn?.booked_on ?? '').slice(0, 7) || 'No date';
			m.set(k, [...(m.get(k) ?? []), b]);
		}
		return [...m.entries()];
	});
	const monthName = (k: string) =>
		k === 'No date' ? k : new Date(k + '-01T00:00:00').toLocaleDateString('en-IN', { month: 'long', year: 'numeric' });
	$effect(() => {
		if (wide && loaded && (!open || !bills.some((b) => b.id === open)) && listed.length) open = listed[0].id;
	});
	$effect(() => {
		if (!loaded) return;
		const u = new URL(location.href);
		if (open) u.searchParams.set('id', open);
		else u.searchParams.delete('id');
		history.replaceState(history.state, '', u);
	});

	const reading = $derived(bills.filter((b) => b.state === 'reading'));
	const shown = $derived(bills.find((b) => b.id === open) ?? null);

	async function chosen(e: Event) {
		const input = e.currentTarget as HTMLInputElement;
		const files = Array.from(input.files ?? []);
		input.value = '';
		if (!files.length) return;
		error = '';
		sending = files.length;
		let ok = 0;
		for (const f of files) {
			try {
				await addBill(f);
				ok++;
			} catch (err) {
				error = message(err);
			}
			sending--;
		}
		if (ok) {
			buzz('select');
			toast(ok === 1 ? 'Bill added. Reading it now.' : `${ok} bills added. Reading them now.`);
		} else buzz('warn');
	}
</script>

<header class="top">
	<h1>Bills</h1>
	<label class="plus" class:busy={sending > 0} title="Add bill photos">
		<input type="file" accept="image/*" multiple onchange={chosen} disabled={sending > 0} />
		<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
		<span class="sr">{sending ? `Sending ${sending}` : 'Add bill photos'}</span>
	</label>
</header>
<p class="muted lead">Photos of shop bills. Pennywise reads each one on this server and adds it to the payment that paid for it.</p>
{#if reading.length}<p class="muted small">Reading {reading.length} {reading.length === 1 ? 'bill' : 'bills'}, a few minutes each.</p>{/if}
{#if error}<div class="error" role="alert">{error}</div>{/if}

<div class="split" class:wide>
	<div class="listcol">
		<div class="search">
			<input type="search" bind:value={q} placeholder="Search shop or amount" aria-label="Search bills" />
		</div>
		<div class="tabs" role="tablist" aria-label="Bills">
			<button role="tab" aria-selected={tab === 'link'} class:on={tab === 'link'} onclick={() => (tab = 'link')}>To link <span>{counts.link}</span></button>
			<button role="tab" aria-selected={tab === 'linked'} class:on={tab === 'linked'} onclick={() => (tab = 'linked')}>Linked <span>{counts.linked}</span></button>
			<button role="tab" aria-selected={tab === 'all'} class:on={tab === 'all'} onclick={() => (tab = 'all')}>All <span>{counts.all}</span></button>
		</div>
		{#each months as [m, list] (m)}
			{@const shut = folded.includes(m)}
			<section class="month">
				<button class="mhead" aria-expanded={!shut} onclick={() => (folded = shut ? folded.filter((x) => x !== m) : [...folded, m])}>
					<svg class="i chev" class:shut viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
					<span>{monthName(m)}</span>
					<span class="muted">{list.length} {list.length === 1 ? 'bill' : 'bills'}</span>
					<b class="num">{inr(list.reduce((a, b) => a + (b.total_minor ?? 0), 0))}</b>
				</button>
				{#if !shut}
					<ul class="list">
						{#each list as b (b.id)}<li class:sel={wide && open === b.id}><BillThumb bill={b} onopen={() => ((open = b.id), buzz('tap'))} /></li>{/each}
					</ul>
				{/if}
			</section>
		{/each}
		{#if loaded && !listed.length}
			<div class="empty">
				<p class="empty-title">{bills.length ? 'Nothing here' : 'No bills yet'}</p>
				<p class="muted">{bills.length ? (tab === 'link' ? 'Every bill has its payment.' : 'No bill matches.') : 'Add a photo of a shop bill with +. Its items and GST show on the payment.'}</p>
			</div>
		{/if}
	</div>
	{#if wide}
		<div class="viewcol">
			{#if shown}{#key shown.id}<BillViewer bill={shown} docked onclose={() => (open = null)} />{/key}{:else}<p class="muted">Pick a bill.</p>{/if}
		</div>
	{/if}
</div>

{#if shown && !wide}<BillViewer bill={shown} onclose={() => (open = null)} />{/if}

<style>
	.top {
		display: flex;
		align-items: center;
		justify-content: space-between;
	}
	.top h1 {
		margin: 0;
	}
	.plus {
		position: relative;
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		border-radius: 12px;
		background: var(--accent);
		color: var(--on-accent);
		cursor: pointer;
	}
	.plus.busy {
		opacity: 0.6;
	}
	.plus input {
		position: absolute;
		width: 1px;
		height: 1px;
		opacity: 0;
	}
	.plus:focus-within {
		outline: 2px solid var(--fg);
		outline-offset: 2px;
	}
	.sr {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip: rect(0 0 0 0);
	}
	.split.wide {
		display: grid;
		grid-template-columns: minmax(0, 420px) minmax(0, 1fr);
		gap: var(--s-6);
		align-items: start;
	}
	.viewcol {
		position: sticky;
		top: var(--s-3);
		max-height: calc(100dvh - var(--s-6));
		overflow-y: auto;
		padding: var(--s-4);
		border-radius: var(--radius);
		background: var(--raised);
	}
	.search {
		position: sticky;
		top: 0;
		z-index: 1;
		padding: var(--s-2) 0;
		background: var(--bg);
	}
	.search input {
		width: 100%;
		border-radius: 999px;
	}
	.tabs {
		display: flex;
		gap: 2px;
		border-bottom: 1px solid var(--line);
		margin-bottom: var(--s-2);
	}
	.tabs button {
		all: unset;
		cursor: pointer;
		min-height: 40px;
		padding: 0 var(--s-3);
		font-size: var(--t-sm);
		font-weight: 600;
		color: var(--muted);
		border-bottom: 2px solid transparent;
		margin-bottom: -1px;
	}
	.tabs button.on {
		color: var(--fg);
		border-bottom-color: var(--accent);
	}
	.tabs button span {
		font-weight: 400;
		color: var(--muted);
	}
	.month {
		margin-top: var(--s-2);
	}
	.mhead {
		all: unset;
		cursor: pointer;
		box-sizing: border-box;
		width: 100%;
		display: grid;
		grid-template-columns: 14px 1fr auto auto;
		align-items: center;
		gap: var(--s-2);
		min-height: 36px;
		font-size: var(--t-sm);
		font-weight: 600;
	}
	.chev {
		width: 14px;
		height: 14px;
		transition: transform var(--t-fast);
	}
	.chev.shut {
		transform: rotate(-90deg);
	}
	li.sel {
		background: rgb(var(--accent-rgb) / 0.1);
		box-shadow: inset 3px 0 0 var(--accent);
	}
	.lead {
		max-width: 60ch;
	}
	section {
		margin-top: var(--s-4);
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.list > li {
		border-bottom: 1px solid var(--line);
	}
	.empty {
		margin-top: var(--s-6, 48px);
		text-align: center;
	}
</style>
