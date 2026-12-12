<script lang="ts">
	import { api, ApiError, message } from './api.ts';
	import { addBill } from './bills.ts';
	import CategoryPicker from './CategoryPicker.svelte';
	import TransferBlock, { type Transfer } from './TransferBlock.svelte';
	import RefundBlock, { type Refunds } from './RefundBlock.svelte';
	import BillBlock from './BillBlock.svelte';
	import type { Split } from './SplitBlock.svelte';
	import AccountTag from './AccountTag.svelte';
	import BillSplit from './BillSplit.svelte';
	import GuessCard from './GuessCard.svelte';
	import BillViewer from './BillViewer.svelte';
	import PaperBill from './bill/PaperBill.svelte';
	import OriginalBill from './bill/OriginalBill.svelte';
	import TypeBill from './bill/TypeBill.svelte';
	import type { Bill } from './bills.ts';
	import Sheet from './Sheet.svelte';
	import { timeAgo } from './dates.ts';
	import { accountName, categoryLabel, ledger, run } from './ledger.svelte.ts';
	import { inr } from './money.ts';
	import { buzz } from './haptics.ts';

	let { id, docked = false }: { id: string; docked?: boolean } = $props();
	let photo = $state<string | null>(null);

	type Line = { line_no: number; amount_minor: number; category_id: string | null; flow: string | null; cat_source: string; note: string | null };
	type Detail = {
		id: string;
		account_id: string;
		booked_on: string;
		amount_minor: number;
		rail: string;
		status: string;
		text: string;
		origin: string;
		updated_at: string;
		category_id: string | null;
		flow: string | null;
		note: string | null;
		reviewed: boolean;
		lines: Line[];
		history: { cmd_id: string; name: string; client: string; at: string }[];
		transfer: Transfer | null;
		refund: Refunds;
		payee: { id: string; name: string; category_id: string | null } | null;
		name: string | null;
		remark: string;
		guess: { txn_id: string; category_id: string; model: string } | null;
		bills: Bill[];
		split: Split | null;
		balance_after_minor: number | null;
		recurring: string | null;
	};
	type TripT = { id: string; name: string; txns: { id: string; how: string }[] };

	let d = $state<Detail | null>(null);
	let error = $state('');
	let info = $state('');
	let busy = $state(false);
	let catValue = $state('');
	let splitOpen = $state(false);
	let typing = $state(false);
	let tab = $state<'details' | 'explain'>('details');
	let view = $state<'split' | 'bill'>('bill');
	let editing = $state(false);
	let editName = $state('');
	let editCat = $state('');
	let editEvery = $state(false);
	let editNote = $state('');
	let unlinkArmed = $state(false);
	let trips = $state<TripT[]>([]);

	const fullDate = (iso: string) =>
		new Date(iso + 'T00:00:00').toLocaleDateString('en-IN', { weekday: 'short', day: 'numeric', month: 'short', year: 'numeric' });

	function tripOf(txn: string): TripT | null {
		return trips.find((t) => t.txns.some((x) => x.id === txn && x.how !== 'remove')) ?? null;
	}

	async function loadTrips() {
		try {
			trips = (await api<{ trips: TripT[] }>('/views/trips')).trips;
		} catch {
			trips = [];
		}
	}

	async function setTrip(to: string, from: string | null) {
		if (from && from !== to) await act('trip.member', { trip_id: from, txn_id: id, mode: 'remove' }, 'Taken off the trip');
		if (to && to !== from) await act('trip.member', { trip_id: to, txn_id: id, mode: 'add' }, 'Added to the trip');
		await loadTrips();
	}

	function startEdit() {
		if (!d) return;
		editName = d.payee?.name ?? '';
		editCat = catValue;
		editEvery = false;
		editNote = d.note ?? '';
		tab = 'details';
		editing = true;
		buzz('tap');
	}

	async function saveEdit() {
		if (!d) return;
		const p = d.payee;
		const note = d.note;
		if (p && editName.trim() && editName.trim() !== p.name) await act('payee.rename', { id: p.id, name: editName.trim() }, 'Name saved');
		if (!split && editCat !== catValue) {
			catValue = editCat;
			await act('txn.categorise', { id, category_id: editCat || null }, 'Category saved');
		}
		if (p && editEvery && editCat) await act('payee.teach', { txn_id: id, category_id: editCat }, `Every ${p.name} payment now uses this`);
		if ((editNote.trim() || null) !== (note || null)) await act('txn.note', { id, note: editNote.trim() }, editNote.trim() ? 'Note saved' : 'Note removed');
		if (!error) editing = false;
	}

	let unlinkTimer: ReturnType<typeof setTimeout> | undefined;
	function unlink(bill: string) {
		if (!unlinkArmed) {
			unlinkArmed = true;
			clearTimeout(unlinkTimer);
			unlinkTimer = setTimeout(() => (unlinkArmed = false), 3000);
			return;
		}
		unlinkArmed = false;
		act('bill.unlink', { id: bill }, 'Bill unlinked');
	}

	async function addPhoto(e: Event) {
		const input = e.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (!file) return;
		try {
			await addBill(file, id);
			buzz('select');
			info = 'Bill added. Reading it now.';
		} catch (err) {
			error = message(err);
		}
	}

	const SOURCE: Record<string, string> = {
		txn: 'You picked it for this payment',
		payee: 'Your rule for this payee',
		rule: 'Guessed from the bank text',
		transfer: 'Set by the transfer',
		alloc: 'Set in the split',
		guess: 'Guessed by the local model on this computer. Pick another to change it',
		import: 'Carried over from your old data',
		none: 'No category yet'
	};
	const explain = $derived.by(() => {
		if (!d) return [];
		const r: { k: string; v: string }[] = [
			{ k: 'Bank text', v: d.text },
			{ k: 'Paid by', v: d.rail.toUpperCase() },
			{ k: 'Came from', v: d.origin === 'import' ? 'Your bank fetch' : d.origin === 'manual' ? 'Typed in by hand' : d.origin }
		];
		if (d.payee) r.push({ k: 'Payee', v: d.payee.name });
		r.push({ k: 'Category', v: `${categoryLabel(catValue) || 'None'}. ${SOURCE[source] ?? source}.` });
		if (d.transfer) r.push({ k: 'Transfer', v: d.transfer.state === 'linked' ? 'Money moved between your own accounts. Not counted as spending.' : 'May be a transfer between your own accounts.' });
		if (d.refund.refund_of) r.push({ k: 'Refund', v: 'Money back for an earlier payment.' });
		if (d.split) r.push({ k: 'Split', v: `Only your part (${inr(d.split.mine_minor)}) counts as spending.` });
		const lb = d.bills.find((b) => b.link_state === 'linked');
		if (lb) {
			const how: Record<string, string> = {
				'same-day': 'Linked by itself: same day, same amount',
				'near-day': 'Linked by itself: one day apart, same amount',
				'card-lag': 'Linked by itself: two days apart, same amount (card)',
				'round-off': 'Linked by itself: same day, amount within 50 paise'
			};
			const by = (lb.details as { linked_by?: string } | null)?.linked_by;
			r.push({ k: 'Bill', v: by ? how[by] ?? by : lb.source === 'user' ? 'You linked it' : 'Linked by itself (best match)' });
		}
		if (d.remark) r.push({ k: 'Remark', v: d.remark });
		return r;
	});

	async function load() {
		try {
			const r: Detail = await api(`/views/txns/${encodeURIComponent(id)}`);
			d = r;
			// A linked transfer shows the category it counts under, even when you set none.
			catValue = r.category_id ?? r.lines[0]?.category_id ?? '';
		} catch (e) {
			error = e instanceof ApiError && e.status === 404 ? 'This payment no longer exists.' : message(e);
		}
	}

	$effect(() => {
		void ledger.seq;
		load();
	});
	$effect(() => {
		void id;
		editing = false;
		tab = 'details';
		loadTrips();
	});

	// F2 edits, like Pennywise 1.
	function keys(e: KeyboardEvent) {
		const t = e.target as HTMLElement | null;
		const typing = !!t && (t.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(t.tagName));
		if (!typing && !e.ctrlKey && !e.metaKey && !e.altKey && d && !editing) {
			if (e.key === 'i' || e.key === 'I') {
				tab = tab === 'explain' ? 'details' : 'explain';
				return;
			}
			if ((e.key === 'r' || e.key === 'R') && !isVoid) {
				act('txn.review', { id, reviewed: !d.reviewed }, d.reviewed ? 'Not reviewed' : 'Marked as reviewed');
				return;
			}
		}
		if (e.key === 'F2' && !editing) {
			e.preventDefault();
			startEdit();
		} else if (e.key === 'Escape' && editing) editing = false;
	}

	const split = $derived((d?.lines ?? []).some((l) => l.line_no > 0));
	const uncounted = $derived(!!d && !split && d.lines.length > 0 && d.lines[0].flow === null);
	const needsCategory = $derived(!!d && d.lines.some((l) => !l.category_id) && !d.reviewed);
	const isVoid = $derived(d?.status === 'void');
	const source = $derived(d?.lines[0]?.cat_source ?? 'none');

	async function act(name: string, args: unknown, done: string) {
		busy = true;
		error = '';
		info = '';
		try {
			await run(name, args, done);
			buzz('select');
			await load();
		} catch (e) {
			buzz('warn');
			error = (e as Error).message;
			await load();
		} finally {
			busy = false;
		}
	}

	const NAMES: Record<string, string> = {
		'txn.create': 'Added',
		'txn.update': 'Edited',
		'txn.categorise': 'Category changed',
		'txn.note': 'Note changed',
		'txn.review': 'Marked as reviewed',
		'txn.void': 'Deleted',
		'txn.restore': 'Restored',
		'alloc.set': 'Split changed',
		undo: 'Undo',
		'import.commit': 'Fetched from your bank',
		'transfer.link': 'Marked as a transfer',
		'transfer.confirm': 'Marked as a transfer',
		'transfer.reject': 'Not a transfer',
		'transfer.set_kind': 'Transfer changed',
		'transfer.scan': 'Transfers found',
		'refund.link': 'Marked as a refund',
		'refund.confirm': 'Marked as a refund',
		'refund.reject': 'Not a refund',
		'refund.expect': 'Waiting for a refund',
		'txn.not_duplicate': 'Not a copy',
		'txn.hide_duplicate': 'Copy hidden',
		'payee.teach': 'Rule for the payee',
		'payee.scan': 'Payees found'
	};
	// Only your own classification can be undone here; bank lines are facts.
	const UNDOABLE = ['txn.categorise', 'txn.review', 'transfer.link', 'transfer.confirm', 'transfer.reject', 'transfer.set_kind', 'refund.link', 'refund.confirm', 'refund.reject', 'refund.expect', 'txn.not_duplicate', 'txn.hide_duplicate', 'payee.teach'];

</script>

{#snippet content()}
	{#if !d}
		{#if error}<div class="error" role="alert">{error}</div>{:else}<p class="muted">Loading…</p>{/if}
	{:else}
		{@const out = d.amount_minor < 0 && d.transfer?.state !== 'linked'}
		{@const read = d.bills.filter((b) => b.state === 'read')}
		{@const main = read.find((b) => b.link_state === 'linked') ?? read[0] ?? null}
		{@const trip = tripOf(id)}
		<header class="head">
			<div class="who">
				<h3 class="name">{d.name ?? d.text}</h3>
				<p class="when">{fullDate(d.booked_on)} · <AccountTag id={d.account_id} pill={false} /></p>
			</div>
			<div class="amount big num" class:in={d.amount_minor > 0} class:out={out} class:void={isVoid}>
				{inr(d.amount_minor, { sign: true })}
			</div>
		</header>
		{#if isVoid}<span class="tag warn">Deleted, not counted</span>{/if}

		<div class="tabs" role="tablist" aria-label="Payment view">
			<button role="tab" aria-selected={tab === 'details'} class:on={tab === 'details'} onclick={() => (tab = 'details')}>Details</button>
			<button role="tab" aria-selected={tab === 'explain'} class:on={tab === 'explain'} onclick={() => (tab = 'explain')}>Explain</button>
			{#if !isVoid && !editing}
				<button class="edit" onclick={startEdit} title="Edit (F2)">Edit</button>
			{/if}
		</div>

		{#if error}<div class="error" role="alert">{error}</div>{/if}
		{#if info}<div class="ok" role="status">{info}</div>{/if}

		{#if tab === 'explain'}
			<dl class="explain">
				{#each explain as r (r.k)}
					<dt>{r.k}</dt>
					<dd>{r.v}</dd>
				{/each}
			</dl>
		{:else if editing}
			<form class="editform" onsubmit={(e) => (e.preventDefault(), saveEdit())}>
				{#if d.payee}
					<label class="field">
						<span class="lbl">Name</span>
						<input bind:value={editName} maxlength="80" />
						<span class="hint">Renames {d.payee.name} on every payment.</span>
					</label>
				{/if}
				{#if !split}
					<div class="field">
						<span class="lbl">Category</span>
						<CategoryPicker value={editCat} direction={d.amount_minor < 0 ? 'out' : 'in'} onchange={(v) => (editCat = v)} />
						{#if d.payee}
							<label class="check"><input type="checkbox" bind:checked={editEvery} /> Use for every {d.payee.name} payment</label>
						{/if}
					</div>
				{/if}
				<label class="field">
					<span class="lbl">Note</span>
					<textarea rows="3" maxlength="1000" bind:value={editNote} placeholder="What was it for?"></textarea>
				</label>
				<div class="row">
					<button class="primary" type="submit" disabled={busy}>Save</button>
					<button type="button" onclick={() => (editing = false)}>Cancel</button>
				</div>
			</form>
		{:else}
			{#if !isVoid}
				<div class="review" class:done={d.reviewed}>
					{#if d.reviewed}
						<span>Reviewed</span>
					{:else}
						<span>Name and category look right?</span>
						<button class="small" disabled={busy} onclick={() => act('txn.review', { id, reviewed: true }, 'Marked as reviewed')}>Mark reviewed</button>
					{/if}
				</div>

				<section class="sect">
					<div class="sect-head"><span class="lbl">{split ? 'My part counts as' : 'Category'}</span></div>
					{#if !split}
						<CategoryPicker
							value={catValue}
							direction={d.amount_minor < 0 ? 'out' : 'in'}
							onchange={(v) => ((catValue = v), act('txn.categorise', { id, category_id: v || null }, 'Category saved'))}
						/>
						{#if source === 'payee' && d.payee}
							<p class="hint">Your rule for {d.payee.name}. <a href="/payees?id={d.payee.id}">Change the rule</a></p>
						{:else if source === 'rule'}
							<p class="hint">Guessed from the bank text. Pick another to change it.</p>
						{:else if source === 'guess'}
							<p class="hint">Guessed by the local model. Pick another to change it.</p>
						{/if}
						{#if d.payee && catValue && source === 'txn' && d.payee.category_id !== catValue}
							<button class="qlink accent" disabled={busy} onclick={() => act('payee.teach', { txn_id: id, category_id: catValue }, `Every ${d!.payee!.name} payment now uses this`)}>
								Use for every {d.payee.name} payment
							</button>
						{/if}
					{:else if d.split && d.split.mine_minor > 0}
						{@const mine = d.lines.find((l) => l.flow !== 'lent')}
						<CategoryPicker value={mine?.category_id ?? ''} direction="out" onchange={(v) => act('split.category', { txn_id: id, category_id: v || null }, 'Category saved')} />
					{/if}
				</section>

				{#if d.guess}<GuessCard guess={d.guess} payee={d.payee?.name ?? null} />{/if}

				{#if uncounted && !d.refund.refund_of}
					<p class="notice">Money in is not counted until you say what it is: income, a refund, or a transfer from your own account.</p>
				{/if}
			{/if}

			{#if d.note || d.remark}
				<section class="sect">
					<div class="sect-head">
						<span class="lbl">{d.note ? 'Note' : 'Bank remark'}</span>
						<button class="qlink" onclick={startEdit}>{d.note ? 'Edit' : 'Add a note'}</button>
					</div>
					<p class="note-text">{d.note || d.remark}</p>
				</section>
			{/if}

			{#if !isVoid && out}
				{#if d.split && main}
					<div class="switch" role="tablist" aria-label="Split or bill">
						<button role="tab" aria-selected={view === 'split'} class:on={view === 'split'} onclick={() => (view = 'split')}>Split, {d.split.shares.length + 1} people</button>
						<button role="tab" aria-selected={view === 'bill'} class:on={view === 'bill'} onclick={() => (view = 'bill')}>Bill</button>
					</div>
				{/if}

				{#if d.split && !(main && view === 'bill')}
					{@const owed = d.split.shares.filter((x) => !x.settled_at).reduce((a, x) => a + x.amount_minor, 0)}
					<section class="sect">
						<div class="sect-head">
							<span class="lbl">Split</span>
							<button class="qlink accent" onclick={() => ((splitOpen = !splitOpen), buzz('tap'))}>{splitOpen ? 'Close' : 'Edit split'}</button>
						</div>
						<p class="splitline">
							Mine {inr(d.split.mine_minor)} of {inr(-d.amount_minor)}.
							{#if owed > 0}<span class="owed">{inr(owed)} still owed</span>{:else}<span class="paid">All paid back</span>{/if}
						</p>
						<ul class="shares">
							{#each d.split.shares as s (s.id)}
								<li><span>{s.name}</span><span class="num" class:paid={!!s.settled_at}>{inr(s.amount_minor)}{s.settled_at ? ', paid' : ''}</span></li>
							{/each}
						</ul>
					</section>
				{/if}
				{#if splitOpen}
					<BillSplit bill={main} split={d.split} txnId={id} paidMinor={-d.amount_minor} onphoto={() => main && (photo = main.id)} />
				{/if}

				{#if main && !(d.split && view === 'split')}
					<section class="sect">
						<div class="sect-head">
							<span class="lbl">Bill</span>
							<span class="acts">
								{#if !d.split}<button class="qlink" onclick={() => ((splitOpen = !splitOpen), buzz('tap'))}>Split with friends</button>{/if}
								<button class="qlink" class:armed={unlinkArmed} onclick={() => unlink(main.id)}>{unlinkArmed ? 'Tap again to unlink' : 'Unlink'}</button>
							</span>
						</div>
						<button class="slip" onclick={() => ((photo = main.id), buzz('tap'))} aria-label="Open the bill">
							<PaperBill bill={main} />
						</button>
						{#if !main.details?.manual}<OriginalBill id={main.id} onopen={() => (photo = main.id)} />{/if}
						<p class="hint">To change the bill, open it. <button class="qlink accent" onclick={() => (photo = main.id)}>Open bill</button></p>
					</section>
				{:else if !main}
					<section class="sect">
						<p class="acts-line">
							<span class="hint">No bill linked.</span>
							<label class="qlink accent">Add photo<input type="file" accept="image/jpeg,image/png,image/webp" hidden onchange={addPhoto} /></label>
							{#if !typing}<button class="qlink" onclick={() => ((typing = true), buzz('tap'))}>Type a bill</button>{/if}
							{#if !d.split}<button class="qlink" onclick={() => ((splitOpen = !splitOpen), buzz('tap'))}>{splitOpen ? 'Close split' : 'Split with friends'}</button>{/if}
						</p>
						{#if typing}<TypeBill txnId={id} shop={d.name ?? ''} day={d.booked_on} onclose={() => (typing = false)} />{/if}
					</section>
				{/if}
				<BillBlock bills={d.bills.filter((b) => b.id !== main?.id)} txnId={id} more={!!main} />

				{#if trips.length}
					<section class="sect">
						<label class="trip">
							<span class="lbl">Trip</span>
							<select value={trip?.id ?? ''} onchange={(e) => setTrip(e.currentTarget.value, trip?.id ?? null)} aria-label="Trip for this payment">
								<option value="">None</option>
								{#each trips as t (t.id)}<option value={t.id}>{t.name}</option>{/each}
							</select>
							{#if trip}<a class="qlink accent" href="/trips?id={trip.id}">Open trip</a>{/if}
						</label>
					</section>
				{/if}
			{/if}

			{#if !isVoid}
				<RefundBlock r={d.refund} txnId={id} amount={d.amount_minor} isTransfer={d.transfer?.state === 'linked'} {busy} {act} />
				{#if !d.refund.refund_of && (d.transfer || !d.refund.refunds.length)}
					<TransferBlock t={d.transfer} txnId={id} amount={d.amount_minor} {busy} {act} />
				{/if}
			{/if}

			<section class="sect">
				<div class="sect-head"><span class="lbl">Details</span></div>
				<p class="raw"><span class="hint">Bank text:</span> {d.text}</p>
				<p>{fullDate(d.booked_on)} · {accountName(d.account_id)}</p>
				{#if d.recurring}<p><span class="hint">Recurring:</span> {d.recurring}</p>{/if}
				{#if d.balance_after_minor != null}<p><span class="hint">Balance after this payment:</span> <span class="num">{inr(d.balance_after_minor)}</span></p>{/if}
				{#if split}
					{#each d.lines as l (l.line_no)}
						<p class="spread"><span>{l.flow === 'lent' && l.note ? l.note : categoryLabel(l.category_id) || 'No category'}</span><span class="num">{inr(l.amount_minor)}</span></p>
					{/each}
				{/if}
				{#if needsCategory && !isVoid}
					<button class="qlink" disabled={busy} onclick={() => act('txn.review', { id, reviewed: true }, 'Marked as reviewed')}>Keep without a category</button>
				{/if}
			</section>

			<details class="history">
				<summary>History ({d.history.length})</summary>
				<ul>
					{#each [...d.history].reverse() as h (h.cmd_id)}
						<li class="spread">
							<span>{NAMES[h.name] ?? h.name} <span class="hint">{timeAgo(h.at)}</span></span>
							{#if UNDOABLE.includes(h.name)}
								<button class="qlink accent" disabled={busy} onclick={() => act('undo', { target: h.cmd_id }, 'Undone')}>Undo</button>
							{/if}
						</li>
					{/each}
				</ul>
			</details>
		{/if}
	{/if}
{/snippet}

<svelte:window onkeydown={keys} />

{#if docked}
	<section class="docked" aria-label="Payment">
		<div class="dhead">
			<h2>Payment</h2>
			<button class="icon" onclick={() => (ledger.openTxn = null)} aria-label="Close"
				><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg></button
			>
		</div>
		<div class="stack">{@render content()}</div>
	</section>
{:else}
	<Sheet title="Payment" onclose={() => (ledger.openTxn = null)}>{@render content()}</Sheet>
{/if}

{#if photo && d}
	{@const b = d.bills.find((x) => x.id === photo)}
	{#if b}<BillViewer bill={b} onclose={() => (photo = null)} />{/if}
{/if}

<style>
	/* Pennywise 1's payment panel: head, Details | Explain, review bar,
	   small labelled sections, quiet text links. */
	.head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
		gap: var(--s-4);
	}
	.who {
		min-width: 0;
	}
	.name {
		margin: 0;
		font-size: var(--t-lg);
		font-weight: 700;
		line-height: 1.2;
		overflow-wrap: anywhere;
	}
	.when {
		margin: 4px 0 0;
		font-size: var(--t-sm);
		color: var(--muted);
	}
	.big {
		font-size: var(--t-figure);
		font-weight: 800;
		line-height: 1.05;
		letter-spacing: -0.02em;
		white-space: nowrap;
	}
	.void {
		text-decoration: line-through;
		color: var(--muted);
	}
	.tabs,
	.switch {
		display: flex;
		align-items: center;
		gap: 2px;
		margin: var(--s-4) 0 var(--s-3);
		border-bottom: 1px solid var(--line);
	}
	.tabs button,
	.switch button {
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
	.tabs button.on,
	.switch button.on {
		color: var(--fg);
		border-bottom-color: var(--accent);
	}
	.tabs .edit {
		margin-left: auto;
		color: var(--accent-ink);
	}
	.tabs button:focus-visible,
	.switch button:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	.switch {
		margin: var(--s-2) 0 0;
	}
	.switch + .sect {
		border-top: 0;
	}
	.review {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s-3);
		padding: var(--s-2) var(--s-3);
		border-radius: var(--radius);
		background: rgb(var(--accent-rgb) / 0.07);
		font-size: var(--t-sm);
	}
	.review.done {
		background: none;
		padding-inline: 0;
		color: var(--in);
		font-weight: 600;
	}
	.review button {
		min-height: 36px;
	}
	.sect {
		display: grid;
		gap: 6px;
		padding: var(--s-3) 0;
		border-top: 1px solid var(--line);
		animation: rise 220ms var(--ease-out) both;
	}
	.review + .sect {
		border-top: 0;
	}
	@keyframes rise {
		from {
			opacity: 0;
			transform: translateY(4px);
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.sect {
			animation: none;
		}
	}
	.sect p {
		margin: 0;
	}
	.sect-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s-3);
		min-height: 28px;
	}
	.lbl {
		font-size: 11px;
		font-weight: 700;
		letter-spacing: 0.08em;
		text-transform: uppercase;
		color: var(--muted);
	}
	.acts {
		display: flex;
		gap: var(--s-4);
	}
	.hint {
		font-size: var(--t-sm);
		color: var(--muted);
	}
	.note-text {
		white-space: pre-wrap;
		line-height: 1.4;
		overflow-wrap: anywhere;
	}
	.raw {
		overflow-wrap: anywhere;
	}
	.splitline {
		font-size: var(--t-sm);
	}
	.shares {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 2px;
	}
	.shares li {
		display: flex;
		justify-content: space-between;
		font-size: var(--t-sm);
	}
	.owed {
		color: var(--warn);
	}
	.paid {
		color: var(--in);
	}
	.slip {
		all: unset;
		cursor: zoom-in;
		display: block;
		border-radius: var(--radius);
	}
	.slip:focus-visible {
		outline: 2px solid var(--accent);
		outline-offset: 2px;
	}
	.acts-line {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px var(--s-4);
	}
	.trip {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		flex-wrap: wrap;
	}
	.trip select {
		min-height: 40px;
	}
	.explain {
		display: grid;
		grid-template-columns: max-content minmax(0, 1fr);
		gap: var(--s-2) var(--s-4);
		margin: 0;
		font-size: var(--t-sm);
	}
	.explain dt {
		color: var(--muted);
	}
	.explain dd {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.editform {
		display: grid;
		gap: var(--s-4);
	}
	.field {
		display: grid;
		gap: 6px;
	}
	.field textarea {
		resize: vertical;
	}
	.check {
		display: flex;
		align-items: center;
		gap: var(--s-2);
		font-size: var(--t-sm);
		min-height: 40px;
	}
	.notice {
		font-size: var(--t-sm);
		color: var(--warn);
		margin: var(--s-2) 0;
	}
	.qlink {
		all: unset;
		cursor: pointer;
		min-height: 32px;
		display: inline-flex;
		align-items: center;
		font-size: var(--t-sm);
		white-space: nowrap;
		color: color-mix(in srgb, var(--fg) 62%, transparent);
	}
	.qlink:hover,
	.qlink:focus-visible {
		color: var(--accent-ink);
		text-decoration: underline;
		text-underline-offset: 3px;
	}
	.qlink.accent {
		color: var(--accent-ink);
	}
	.qlink.armed {
		color: var(--danger);
		font-weight: 600;
	}
	.qlink:disabled {
		opacity: 0.5;
	}
	.history {
		border-top: 1px solid var(--line);
	}
	.history > summary {
		min-height: 44px;
		display: flex;
		align-items: center;
		font-size: var(--t-sm);
		font-weight: 600;
		color: var(--muted);
		cursor: pointer;
	}
	.history ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.history li {
		padding: var(--s-2) 0;
		border-top: 1px solid var(--line);
		font-size: var(--t-sm);
	}
	.docked {
		height: 100%;
		overflow: auto;
		overscroll-behavior: contain;
		padding: 0 var(--s-5) var(--s-6);
	}
	.dhead {
		position: sticky;
		top: 0;
		z-index: 1;
		display: flex;
		align-items: center;
		justify-content: space-between;
		padding: var(--s-4) 0 var(--s-2);
		background: var(--raised);
	}
	.dhead h2 {
		margin: 0;
		font-size: var(--t-sm);
		color: var(--muted);
		font-weight: 600;
	}
</style>
