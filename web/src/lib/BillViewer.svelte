<!-- One bill (build step 15): the photo, what the reader found on it, and the
     payment it belongs to. Opened from the bills page and the payment sheet. -->
<script lang="ts">
	import { api, message } from './api.ts';
	import { paise, photoUrl, type Bill } from './bills.ts';
	import { dayLabel } from './dates.ts';
	import { buzz } from './haptics.ts';
	import { ledger, run, type TxnRow } from './ledger.svelte.ts';
	import { inr } from './money.ts';
	import Sheet from './Sheet.svelte';
	import BillLive from './BillLive.svelte';
	import PaperBill from './bill/PaperBill.svelte';

	let { bill, onclose, docked = false }: { bill: Bill; onclose: () => void; docked?: boolean } = $props();
	// Docked on the Bills page (Pennywise 1): the read bill fills the pane; Compare
	// puts the photo beside it. The choice is remembered.
	let compare = $state(typeof localStorage !== 'undefined' && localStorage.getItem('pw.billCompare') === '1');
	function setCompare(v: boolean) {
		compare = v;
		localStorage.setItem('pw.billCompare', v ? '1' : '0');
		buzz('tap');
	}

	let busy = $state(false);
	let error = $state('');
	let zoom = $state(false);
	let picking = $state(false);
	let confirmRemove = $state(false);
	let near = $state<TxnRow[]>([]);
	// The category the model picked for the whole bill, and the matching
	// category in this ledger (sub first), so one tap files the payment.
	const billCat = $derived(bill.details?.category?.category ? bill.details.category : null);
	const catId = $derived.by(() => {
		if (!billCat) return null;
		const low = (x?: string | null) => (x ?? '').trim().toLowerCase();
		const top = ledger.categories.find((c) => !c.parent_id && low(c.name) === low(billCat.category));
		const sub = top && ledger.categories.find((c) => c.parent_id === top.id && low(c.name) === low(billCat.subcategory));
		return (sub ?? top)?.id ?? null;
	});


	async function act(name: string, args: unknown, done: string, close = false) {
		busy = true;
		error = '';
		try {
			await run(name, args, done);
			buzz('select');
			if (close) onclose();
		} catch (e) {
			buzz('warn');
			error = (e as Error).message;
		} finally {
			busy = false;
		}
	}

	async function reread() {
		busy = true;
		error = '';
		try {
			await api(`/bills/${encodeURIComponent(bill.id)}/read`, { method: 'POST' });
			buzz('tap');
		} catch (e) {
			error = message(e);
		} finally {
			busy = false;
		}
	}

	/** Money out in the bill's month (and the month before), closest amount first. */
	async function pick() {
		picking = true;
		buzz('tap');
		const day = bill.bill_on ?? bill.created_at.slice(0, 10);
		const m = day.slice(0, 7);
		try {
			const r = await api<{ txns: TxnRow[] }>(`/views/txns?month=${m}&limit=500`);
			const total = bill.total_minor ?? 0;
			const t0 = Date.parse(day);
			near = r.txns
				.filter((t) => t.amount_minor < 0 && t.status !== 'void')
				.sort((a, b) => {
					const da = Math.abs(-a.amount_minor - total) + Math.abs(Date.parse(a.booked_on) - t0) / 8.64e5;
					const db = Math.abs(-b.amount_minor - total) + Math.abs(Date.parse(b.booked_on) - t0) / 8.64e5;
					return da - db;
				})
				.slice(0, 12);
		} catch (e) {
			error = message(e);
		}
	}
</script>

{#snippet body()}
	<div class="viewer" class:nophoto={bill.details?.manual || (docked && !compare)} class:docked>
		{#if !bill.details?.manual && (!docked || compare)}
			<!-- LEFT: the photo; tap to zoom, scroll the zoomed bill. -->
			<div class="pane">
				<button class="photo" class:zoom onclick={() => ((zoom = !zoom), buzz('tap'))} aria-label={zoom ? 'Fit the whole bill' : 'Zoom in'}>
					<img src={photoUrl(bill.id)} alt="The bill" />
				</button>
				<span class="hint">{zoom ? 'Tap to fit' : 'Tap to zoom'}</span>
			</div>
		{/if}

		<!-- RIGHT: what was read (tap a value to change it), the payment, the actions. -->
		<div class="side">
			<div class="tools" role="toolbar" aria-label="Bill actions">
				{#if bill.txn}
					<button class="tool" disabled={busy} title="Unlink" aria-label="Take the bill off its payment" onclick={() => act('bill.unlink', { id: bill.id }, 'Bill taken off the payment')}>
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 15l6-6M10.5 6.5l1.8-1.8a4 4 0 0 1 5.7 5.7l-1.8 1.8M13.5 17.5l-1.8 1.8a4 4 0 0 1-5.7-5.7l1.8-1.8M4 4l16 16" /></svg>
						<span>Unlink</span>
					</button>
				{:else}
					<button class="tool" class:on={picking} disabled={bill.state === 'reading'} aria-label="Link to a payment" onclick={() => (picking ? (picking = false) : pick())}>
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 15l6-6M10.5 6.5l1.8-1.8a4 4 0 0 1 5.7 5.7l-1.8 1.8M13.5 17.5l-1.8 1.8a4 4 0 0 1-5.7-5.7l1.8-1.8" /></svg>
						<span>{picking ? 'Cancel' : 'Link'}</span>
					</button>
				{/if}
				{#if bill.txn}
					<button class="tool" aria-label="Open the payment" onclick={() => ((ledger.openTxn = bill.txn!.id), onclose())}>
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 7h16M4 12h16M4 17h10" /></svg>
						<span>Payment</span>
					</button>
				{/if}
				{#if !bill.details?.manual}
					<button class="tool" disabled={busy || bill.state === 'reading'} aria-label="Read the bill again" onclick={reread}>
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 11a8 8 0 1 0-2.3 5.7M20 4v7h-7" /></svg>
						<span>Read again</span>
					</button>
				{/if}
				{#if bill.txn}
					<button class="tool" aria-label="Split the payment" onclick={() => ((ledger.openTxn = bill.txn!.id), onclose())}>
						<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="8" cy="9" r="3" /><circle cx="16" cy="9" r="3" /><path d="M3 19c1-3 3-4 5-4s4 1 5 4M11 19c1-3 3-4 5-4s4 1 5 4" /></svg>
						<span>Split</span>
					</button>
				{/if}
				<button class="tool danger" aria-label="Remove this bill" onclick={() => ((confirmRemove = !confirmRemove), buzz('tap'))}>
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 7h14M10 7V4h4v3M7 7l1 13h8l1-13" /></svg>
					<span>Remove</span>
				</button>
			</div>

			{#if billCat}
				<div class="catrow">
					<span class="bcat">{billCat.category}{billCat.subcategory ? ` › ${billCat.subcategory}` : ''} <span class="muted">(suggested)</span></span>
					{#if bill.txn && catId}
						<button class="usecat" disabled={busy} onclick={() => act('txn.categorise', { id: bill.txn!.id, category_id: catId }, 'Payment category set from the bill')}>Use on payment</button>
					{/if}
				</div>
			{/if}

			{#if confirmRemove}
				<div class="confirm" role="alert">
					<span>Remove this bill and its photo?</span>
					<button class="danger" disabled={busy} onclick={() => act('bill.remove', { id: bill.id }, 'Bill removed', true)}>Remove it</button>
					<button disabled={busy} onclick={() => (confirmRemove = false)}>Keep</button>
				</div>
			{/if}

			{#if bill.details?.manual}<p class="muted small">Typed by hand in the widget: no photo.</p>{/if}

			{#if bill.state === 'reading'}
				<BillLive id={bill.id} />
			{:else if bill.state === 'failed'}
				<div class="box warn">
					<strong>Could not read this bill</strong>
					{#if bill.error}<span class="muted small">{bill.error}</span>{/if}
					<button disabled={busy} onclick={reread}>Read it again</button>
				</div>
			{:else}
				<PaperBill {bill} editable />
				<p class="muted small tip">Tap a name, a quantity, an amount or the total to change it.</p>
			{/if}

{#if bill.txn}
			<section class="box" class:warn={bill.link_state === 'suggested'}>
				<strong>{bill.link_state === 'suggested' ? 'Is it for this payment?' : 'Paid with'}</strong>
				<button class="pay" onclick={() => ((ledger.openTxn = bill.txn!.id), onclose())}>
					<span class="spread">
						<span class="text">{bill.txn.payee ?? bill.txn.text}</span>
						<span class="amount num out">{inr(bill.txn.amount_minor, { sign: true })}</span>
					</span>
					<span class="muted small">{dayLabel(bill.txn.booked_on)}</span>
				</button>
				{#if bill.link_state === 'suggested'}
					<div class="row">
						<button class="primary" disabled={busy} onclick={() => act('bill.confirm', { id: bill.id }, 'Bill added to the payment')}>Yes</button>
						<button disabled={busy} onclick={() => act('bill.unlink', { id: bill.id }, 'Not this payment')}>No</button>
					</div>
				{:else}
					<button class="link" disabled={busy} onclick={() => act('bill.unlink', { id: bill.id }, 'Bill taken off the payment')}>
						Not this payment
					</button>
				{/if}
			</section>
		{:else if bill.state !== 'reading' && picking}
			<section class="box">
				<strong>Which payment was it?</strong>
				{#if !picking}
					<span class="muted small">No payment matched the total and the day. Pick it yourself.</span>
					<button onclick={pick}>Pick the payment</button>
				{:else}
					<ul class="near">
						{#each near as t (t.id)}
							<li>
								<button class="pay" disabled={busy} onclick={() => act('bill.link', { id: bill.id, txn_id: t.id }, 'Bill added to the payment')}>
									<span class="spread">
										<span class="text">{t.payee ?? t.text}</span>
										<span class="amount num out">{inr(t.amount_minor, { sign: true })}</span>
									</span>
									<span class="muted small">{dayLabel(t.booked_on)}</span>
								</button>
							</li>
						{:else}
							<li class="muted small">No money out that month.</li>
						{/each}
					</ul>
				{/if}
			</section>
		{/if}

		{#if error}<div class="error" role="alert">{error}</div>{/if}
		</div>
	</div>
{/snippet}

{#if docked}
	<section class="vdock" aria-label="Bill">
		<header class="vhead">
			{#if !bill.details?.manual}
				<button class="thumb" onclick={() => setCompare(!compare)} aria-label={compare ? 'Hide the photo' : 'Show the photo beside the bill'}>
					<img src={photoUrl(bill.id)} alt="" />
				</button>
			{/if}
			<div class="vt">
				<h2>{bill.merchant?.trim() || 'Bill'}</h2>
				<span class="muted small">{bill.bill_on ? dayLabel(bill.bill_on) : 'No date'}</span>
			</div>
			<div class="vr">
				{#if bill.total_minor != null}<b class="num">{inr(bill.total_minor)}</b>{/if}
				<span class="pill" class:ok={bill.link_state === 'linked'}>{bill.state === 'reading' ? 'reading' : bill.state === 'failed' ? 'not read' : bill.link_state === 'linked' ? 'linked' : 'to link'}</span>
			</div>
			{#if !bill.details?.manual}
				<button class="cmp" class:on={compare} aria-pressed={compare} onclick={() => setCompare(!compare)}>Compare</button>
			{/if}
		</header>
		{@render body()}
	</section>
{:else}
	<Sheet title={bill.merchant?.trim() || 'Bill'} {onclose} wide>{@render body()}</Sheet>
{/if}

<style>
	.catrow {
		display: flex;
		align-items: center;
		flex-wrap: wrap;
		gap: var(--s-2);
	}
	.bcat {
		padding: 4px 12px;
		border-radius: 999px;
		border: 1px solid var(--line);
		font-size: var(--t-sm);
	}
	.usecat {
		min-height: 36px;
		font-size: var(--t-sm);
	}
	.vdock {
		display: grid;
		gap: var(--s-3);
	}
	.vhead {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		padding-bottom: var(--s-3);
		border-bottom: 1px solid var(--line);
	}
	.vhead .thumb {
		all: unset;
		cursor: pointer;
		flex: none;
		width: 40px;
		height: 52px;
		border-radius: 6px;
		overflow: hidden;
		background: var(--surface);
	}
	.vhead .thumb img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.vt {
		flex: 1;
		min-width: 0;
		display: grid;
	}
	.vt h2 {
		margin: 0;
		font-size: 17px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.vr {
		display: grid;
		justify-items: end;
		gap: 2px;
	}
	.pill {
		font-size: 11px;
		font-weight: 700;
		padding: 1px 8px;
		border-radius: 999px;
		color: var(--warn);
		background: rgb(var(--accent-rgb) / 0.1);
	}
	.pill.ok {
		color: var(--in);
	}
	.cmp {
		min-height: 36px;
		font-size: var(--t-sm);
	}
	.cmp.on {
		color: var(--accent-ink);
		border-color: var(--accent);
	}
	.viewer.docked.nophoto {
		grid-template-columns: minmax(0, 1fr) !important;
	}
	.viewer {
		display: grid;
		gap: var(--s-4);
	}
	@media (min-width: 860px) {
		.viewer {
			grid-template-columns: minmax(0, 1.1fr) minmax(320px, 1fr);
			align-items: start;
		}
		.viewer.nophoto {
			grid-template-columns: minmax(0, 560px);
			justify-content: center;
		}
		.pane {
			position: sticky;
			top: 0;
		}
		.pane .photo,
		.pane .photo img {
			max-height: 78dvh;
		}
	}
	.pane {
		display: grid;
		gap: 4px;
	}
	.hint {
		font-size: var(--t-xs);
		color: var(--muted);
		text-align: center;
	}
	.side {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: var(--s-3);
		min-width: 0;
	}
	.viewer {
		min-width: 0;
	}
	.pay .spread {
		min-width: 0;
	}
	.tools {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.tool {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-height: 40px;
		padding: 0 12px;
		border-radius: 10px;
		background: none;
		border: 1px solid var(--line);
		color: var(--fg);
		font-size: var(--t-sm);
	}
	.tool svg {
		width: 17px;
		height: 17px;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.tool.on {
		color: var(--accent-ink);
		border-color: var(--accent);
	}
	.tool.danger {
		color: var(--danger);
	}
	.confirm {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--s-2) var(--s-3);
		padding: var(--s-3);
		border-radius: var(--radius-sm);
		background: var(--danger-bg);
	}
	.tip {
		margin: 0;
	}
	.photo {
		display: block;
		width: 100%;
		max-height: 46vh;
		overflow: hidden;
		padding: 0;
		background: var(--surface);
		border-radius: var(--radius);
	}
	.photo img {
		display: block;
		width: 100%;
		max-height: 46vh;
		object-fit: contain;
	}
	.photo.zoom {
		max-height: none;
		overflow: auto;
	}
	.photo.zoom img {
		max-height: none;
		width: 200%;
		max-width: none;
	}
	.amount {
		font-weight: 700;
	}
	.out {
		color: var(--out);
	}
	.near {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.box {
		display: grid;
		gap: var(--s-2);
		padding: var(--s-3);
		border-radius: var(--radius);
		background: var(--surface);
	}
	.box.warn {
		background: var(--warn-bg);
	}
	.pay {
		display: grid;
		gap: 2px;
		width: 100%;
		padding: var(--s-2) 0;
		background: none;
		border-radius: 0;
		text-align: left;
		border-top: 1px solid var(--line);
	}
	.pay .text {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.link {
		justify-self: start;
		background: none;
		padding: 0;
		min-height: 44px;
		color: var(--accent-ink);
	}
	.danger {
		color: var(--danger);
	}
</style>
