<script lang="ts">
	// One receipt: the photo (click to zoom), what was read from it, the
	// payment it is linked to, and what to do with it.
	import { store, M } from '#lib/store.svelte.ts';
	import { replay, holdConfirm, decodeText, velocityTilt } from '#lib/motion.ts';
	import LinkPicker from './LinkPicker.svelte';
	import BillEditor from './BillEditor.svelte';
	import BillSlip from './BillSlip.svelte';
	import BillBoard from './BillBoard.svelte';
	import { receiptCommands, receiptNotes, rowsFromItems, slipLines, type BillRow } from './bill-lines';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import CategoryPicker from '#lib/sections/CategoryPicker.svelte';
	import Icon from '#lib/ui/Icon.svelte';

	let { receipt, onclose }: { receipt: any; onclose?: () => void } = $props();
	// Read again: a second click within 4 s confirms, because the new reading
	// replaces what was read and any edits made by hand.
	let rereadArmed = $state(false);
	let rereadTimer: ReturnType<typeof setTimeout>;
	function readAgain() {
		if (!rereadArmed) {
			rereadArmed = true;
			clearTimeout(rereadTimer);
			rereadTimer = setTimeout(() => (rereadArmed = false), 4000);
			return;
		}
		rereadArmed = false;
		store.rereadReceipt(receipt.id);
	}

	let zoom = $state(false);
	let editing = $state(false);
	let rows = $state<BillRow[]>([]);
	let head = $state({ merchant: '', date: '', total: '' });
	function startEdit() {
		rows = rowsFromItems(receipt.items ?? []);
		if (rows.length === 0) rows = [{ d: '', q: '', p: '' }];
		head = { merchant: receipt.merchant ?? '', date: receipt.date ?? '', total: String(receipt.total ?? '') };
		editing = true;
	}
	async function saveEdit() {
		const before = { merchant: receipt.merchant ?? '', date: receipt.date ?? '', total: String(receipt.total ?? '') };
		const cmds = receiptCommands(receipt.id, rowsFromItems(receipt.items ?? []), rows, before, head);
		const items = rows.filter((r) => r.d.trim()).map((r, i) => ({ line: r.line ?? 1000 + i, description: r.d.trim(), qty: r.q === '' ? null : Number(r.q), amount: r.p === '' ? null : Number(r.p) }));
		await store.saveReceiptItems(receipt.id, cmds, items, { merchant: head.merchant, date: head.date, total: Number(head.total) || receipt.total });
	}
	let linking = $state(false);
	let armed = $state(false);
	let armTimer: ReturnType<typeof setTimeout>;
	let removeBtn = $state<HTMLButtonElement>();

	const txn = $derived(receipt.transactionId ? store.transactions.find((t: any) => t.id === receipt.transactionId) : null);
	// A payment Pennywise thinks this bill is for, waiting for a yes.
	const guess = $derived(!txn && receipt.suggestedTxn ? store.transactions.find((t: any) => t.id === receipt.suggestedTxn) : null);
	const billCat = $derived(receipt.category?.category ? receipt.category : null);
	const catDiffers = $derived(!!(txn && billCat && (txn.category !== billCat.category || (txn.subcategory || '') !== (billCat.subcategory || ''))));
	const people = $derived(txn?.split?.people?.length ?? 0);
	const hasPhoto = $derived(!!receipt.storedPath || !!receipt.imageSaved);
	const r2 = (n: number | null | undefined) => (n == null ? '–' : '₹' + M.formatGrouped(Math.abs(Number(n))));
	const stateText: Record<string, string> = { unmatched: 'To link', linked: 'Linked', cash: 'Paid in cash', ignored: 'Not a bill' };
	// A bill with no item lines but a subtotal, fees or tax still gets the
	// slip, which knows when the tax is already in a fee (QA R2-9).
	const slip = $derived(!slipLines(receipt).empty);
	const notes = $derived(receiptNotes(receipt, slip && !editing));
	const title = $derived(receipt.merchant || (txn ? M.transactionDisplayName(txn, store.merchantNames) : '') || 'Receipt');

	// Before the bank sends the payment: category, trip and note wait on the
	// bill and go onto the payment when the two are linked.
	const waiting = $derived(!txn && receipt.state === 'unmatched' && receipt.readState === 'read');
	const plan = $derived(receipt.plan ?? { category: '', subcategory: '', tripId: null, note: '' });
	let pickingCat = $state(false);
	let noteDraft = $state('');
	let noteFor = '';
	$effect(() => {
		const id = receipt.id;
		const saved = receipt.plan?.note ?? '';
		// Sync from the saved note for a new bill, or when the field is not being typed in.
		if (id !== noteFor || document.activeElement?.id !== 'bill-note') noteDraft = saved;
		noteFor = id;
	});
	function setPlan(p: Partial<typeof plan>) {
		store.planReceipt(receipt.id, { ...plan, ...p });
	}
	const planCat = $derived(plan.category ? plan.category + (plan.subcategory ? ' › ' + plan.subcategory : '') : '');
	const hasItems = $derived((receipt.items ?? []).length > 0);

	function confirmRemove() {
		store.removeReceipt(receipt.id);
		onclose?.();
	}
	function remove() {
		if (!armed) {
			armed = true;
			replay(removeBtn, 'shake');
			clearTimeout(armTimer);
			armTimer = setTimeout(() => (armed = false), 3500);
			return;
		}
		armed = false;
		store.removeReceipt(receipt.id);
		onclose?.();
	}
</script>

<article class="view">
	<header>
		<CatAvatar category={receipt.category?.category} amount={-1} size={40} />
		<div class="ttl">
			<h2 use:decodeText={title}>{title}</h2>
			<span class="sub">{receipt.date ? M.formatDate(receipt.date) : 'No date'}{receipt.time ? ' · ' + M.formatClock(receipt.time) : ''}{receipt.platform ? ' · ' + receipt.platform : ''}</span>
		</div>
		<div class="tot">
			<span class="num big">{r2(receipt.total)}</span>
			<span class="state s-{receipt.state}">{stateText[receipt.state] ?? receipt.state}</span>
		</div>
		{#if onclose}<button class="close hit" aria-label="Close" onclick={onclose}><Icon name="close" /></button>{/if}
	</header>

	{#if linking}
		<LinkPicker {receipt} oncancel={() => (linking = false)} onpick={(id) => { store.linkReceipt(receipt.id, id); linking = false; }} />
	{:else}
		<div class="actions">
			{#if receipt.state === 'linked'}
				<button class="btn" onclick={() => store.unlinkReceipt(receipt.id)}>Unlink</button>
			{:else}
				<button class="btn primary" onclick={() => (linking = true)}>Link to a payment</button>
			{/if}
			<button class="btn" onclick={() => store.openViewer(receipt.id)}>Open viewer</button>
			<button class="btn" onclick={startEdit}>Edit bill</button>
			{#if receipt.imageSaved !== false}<button class="btn" onclick={readAgain}>{rereadArmed ? 'Click again: your edits are replaced' : 'Read again'}</button>{/if}
			{#if receipt.state !== 'cash'}<button class="btn" onclick={() => store.receiptCash(receipt.id)}>Paid in cash</button>{/if}
			{#if receipt.state !== 'ignored'}<button class="btn" onclick={() => store.receiptIgnore(receipt.id)}>Not a bill</button>{/if}
			<span class="spacer"></span>
			<button class="btn danger" bind:this={removeBtn} use:holdConfirm={{ onConfirm: confirmRemove }}>Hold to remove</button>
		</div>
	{/if}

	{#if guess}
		<div class="guess">
			<span>Is this the payment? <b>{M.transactionDisplayName(guess, store.merchantNames)}</b> on {M.formatDate(guess.date)}, <span class="num">{M.formatAmount(guess)}</span></span>
			<span class="acts">
				<button class="btn primary" onclick={() => store.confirmReceipt(receipt.id, guess.id)}>Yes</button>
				<button class="btn" onclick={() => store.unlinkReceipt(receipt.id)}>No</button>
			</span>
		</div>
	{/if}

	{#if waiting}
		<div class="waiting">
			<p class="sub">The payment hasn't come from the bank yet. Split, file and add it to a trip here, and it all goes onto the payment when it comes.</p>
			<div class="tools" role="toolbar" aria-label="What to do with the payment when it comes">
				{#if !hasItems}
					<button class="btn" class:set={!!planCat} aria-expanded={pickingCat} onclick={() => (pickingCat = !pickingCat)}>{planCat || 'Category'}</button>
				{/if}
				{#if store.trips.length}
					<label class="trip">
						<span>Trip</span>
						<select value={plan.tripId ?? ''} onchange={(e) => setPlan({ tripId: e.currentTarget.value || null })} aria-label="Trip for this bill">
							<option value="">None</option>
							{#each store.trips as tr (tr.id)}<option value={tr.id}>✈ {tr.name}</option>{/each}
						</select>
					</label>
				{/if}
				<input id="bill-note" class="note" bind:value={noteDraft} placeholder="Note" maxlength="1000" aria-label="Note for the payment"
					onchange={() => { if (noteDraft.trim() !== (plan.note ?? '')) setPlan({ note: noteDraft.trim() }); }} />
			</div>
			{#if pickingCat}
				<CategoryPicker amount={-1} current={plan.category} onpick={(c, sub) => { setPlan({ category: c, subcategory: sub }); pickingCat = false; }} />
			{/if}
		</div>
	{/if}

	{#if txn}
		<div class="tools" role="toolbar" aria-label="What to do with the payment">
			{#if txn.amount < 0}<a class="btn" href="/split/{txn.id}">{people ? 'Edit split' : 'Split by amount'}</a>{/if}
			{#if store.trips.length}
				<label class="trip">
					<span>Trip</span>
					<select value={txn.tripId ?? ''} onchange={(e) => {
						const v = e.currentTarget.value;
						if (v) store.addToTrip(v, txn.id);
						else if (txn.tripId != null) store.removeFromTrip(txn.tripId, txn.id);
					}} aria-label="Trip for this payment">
						<option value="">None</option>
						{#each store.trips as tr (tr.id)}<option value={tr.id}>✈ {tr.name}</option>{/each}
					</select>
				</label>
			{/if}
			{#if catDiffers && billCat}
				<button class="btn" onclick={() => store.setCategory(txn, billCat.category, billCat.subcategory ?? '', false)}>
					Use {billCat.category}{billCat.subcategory ? ' › ' + billCat.subcategory : ''} on the payment
				</button>
			{/if}
		</div>
		<a class="linked" href="/transactions" onclick={() => { store.clearFilters(); store.openId = txn.id; }}>
			<span>Paid by <b>{M.transactionDisplayName(txn, store.merchantNames)}</b> on {M.formatDate(txn.date)}, ••{txn.last4}</span>
			<span class="num">{M.formatAmount(txn)}</span>
		</a>
	{/if}

	<div class="body" class:nophoto={!hasPhoto}>
		{#if hasPhoto}
			<button class="photo" class:zoom use:velocityTilt onclick={() => store.openViewer(receipt.id)} aria-label="Open the bill viewer">
				<img src={store.photoUrl(receipt.id)} alt="The receipt" loading="lazy" />
			</button>
		{/if}
		<div class="read">
			{#if editing}
				<div class="head-fields">
					<label><span>Shop</span><input bind:value={head.merchant} placeholder="Shop name" /></label>
					<label><span>Date</span><input type="date" bind:value={head.date} /></label>
					<label><span>Total</span><input class="num" bind:value={head.total} inputmode="decimal" /></label>
				</div>
				<BillEditor bind:rows target={Number(head.total) || null} saveLabel="Save changes" onsave={saveEdit} ondone={() => (editing = false)} oncancel={() => (editing = false)} />
			{:else if slip && (txn || hasItems)}
				<!-- One bill table for every state (linked, waiting, unlinked, payment not loaded yet): the same columns always -->
				<BillBoard {receipt} txn={txn ?? null} />
			{:else if slip}
				<BillSlip {receipt} />
			{:else}
				<p class="sub">No items on this bill yet. Use Edit bill to type them.</p>
			{/if}
			<dl>
				{#if editing || !slip}<dt class="b">Total</dt><dd class="num b">{r2(receipt.total)}</dd>{/if}
				{#if receipt.paymentMethod}<dt>Paid by</dt><dd>{receipt.paymentMethod}</dd>{/if}
				{#if receipt.category?.category}<dt>Category</dt><dd>{receipt.category.category}{receipt.category.subcategory ? ' › ' + receipt.category.subcategory : ''}</dd>{/if}
			</dl>
			{#if notes.length > 0}
				<ul class="warn">
					{#each notes as w, i (i)}<li>{w}</li>{/each}
				</ul>
			{/if}
		</div>
	</div>
</article>

<style>
	.waiting {
		display: grid;
		gap: 8px;
	}
	.btn.set {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.note {
		flex: 1 1 10em;
		min-width: 8em;
		min-height: 34px;
		padding: 0 10px;
		border-radius: var(--r-md);
		border: 1px solid var(--line, rgba(127, 127, 127, 0.3));
		background: var(--raised);
		color: inherit;
		font: inherit;
		font-size: 13px;
	}
	.view {
		display: grid;
		gap: 12px;
		align-content: start;
	}
	header {
		display: flex;
		align-items: center;
		gap: 12px;
	}
	.ttl {
		flex: 1;
		min-width: 0;
		display: grid;
	}
	h2 {
		margin: 0;
		font-size: 18px;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.sub {
		font-size: 12px;
		color: var(--dim-2);
		margin: 0;
	}
	.tot {
		display: grid;
		justify-items: end;
		gap: 2px;
	}
	.big {
		font-size: 20px;
		font-weight: 700;
	}
	.state {
		font-size: 11px;
		font-weight: 700;
		padding: 2px 8px;
		border-radius: var(--r-sm);
		background: var(--chip);
	}
	.s-unmatched {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.s-linked {
		background: var(--credit-container);
		color: var(--credit);
	}
	.close {
		width: 32px;
		height: 32px;
		border-radius: var(--r-md);
		display: grid;
		place-items: center;
		color: var(--dim-1);
	}
	.close:hover {
		background: var(--fill-hover);
	}
	.actions {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.spacer {
		flex: 1;
	}
	.btn {
		min-height: 34px;
		padding: 0 12px;
		border-radius: var(--r-md);
		font-size: 13px;
		font-weight: 700;
		background: var(--chip);
	}
	a.btn {
		display: inline-flex;
		align-items: center;
	}
	.btn:hover {
		background: var(--chip-hover);
	}
	.btn.primary {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.btn.danger {
		color: var(--debit);
		background: none;
	}
	.btn.danger:hover {
		background: var(--debit-container);
	}
	.tools {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		align-items: center;
	}
	.tools a.btn {
		text-decoration: none;
	}
	.trip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-size: 13px;
		color: var(--dim-2);
	}
	.trip select {
		font: inherit;
		color: var(--fg);
		background: var(--chip);
		border: 0;
		border-radius: var(--r-sm);
		padding: 6px 8px;
	}
	.guess {
		display: grid;
		gap: 8px;
		padding: 10px 12px;
		border-radius: var(--r-md);
		background: var(--accent-container);
		font-size: 13px;
	}
	.guess .acts {
		display: flex;
		gap: 6px;
	}
	.linked {
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding: 8px 12px;
		border-radius: var(--r-md);
		background: var(--credit-container);
		font-size: 13px;
		text-decoration: none;
	}
	/* The amount never breaks after its minus sign (QA R3-7). */
	.linked .num {
		flex: none;
		white-space: nowrap;
	}
	.body {
		display: grid;
		grid-template-columns: minmax(0, 220px) minmax(0, 1fr);
		gap: 16px;
		align-items: start;
	}
	.body.nophoto {
		grid-template-columns: minmax(0, 1fr);
	}
	.photo {
		display: block;
		padding: 0;
		border-radius: var(--r-md);
		overflow: hidden;
		background: var(--sunken);
		cursor: zoom-in;
		max-height: 520px;
		overflow-y: auto;
		overscroll-behavior: contain;
	}
	.photo img {
		display: block;
		width: 100%;
	}
	.photo.zoom {
		position: fixed;
		inset: 24px;
		z-index: 60;
		max-height: none;
		cursor: zoom-out;
		box-shadow: var(--elev);
		display: grid;
		place-items: start center;
		background: rgb(0 0 0 / 0.85);
	}
	.photo.zoom img {
		width: auto;
		max-width: 100%;
	}
	.head-fields {
		display: grid;
		grid-template-columns: minmax(0, 1.4fr) minmax(0, 1fr) minmax(0, 0.8fr);
		gap: 8px;
	}
	.head-fields label {
		display: grid;
		gap: 3px;
		font-size: 11px;
		font-weight: 600;
		color: var(--dim-3);
	}
	.head-fields input {
		min-width: 0;
		height: 32px;
		padding: 0 8px;
		border-radius: var(--r-sm);
		background: var(--raised);
		border: 1px solid transparent;
		font-size: 13px;
		color: var(--fg);
	}
	.head-fields input:focus {
		border-color: var(--accent);
	}
	.read {
		display: grid;
		gap: 10px;
		min-width: 0;
	}
	dl {
		margin: 0;
		display: grid;
		grid-template-columns: 1fr auto;
		gap: 4px 16px;
		font-size: 13px;
	}
	dt {
		color: var(--dim-2);
	}
	dd {
		margin: 0;
		text-align: right;
	}
	.warn {
		margin: 0;
		padding: 8px 12px 8px 26px;
		border-radius: var(--r-md);
		background: color-mix(in srgb, var(--pending) 12%, transparent);
		color: var(--pending);
		font-size: 12px;
	}
	@media (max-width: 899px) {
		.body {
			grid-template-columns: minmax(0, 1fr);
		}
		.photo {
			max-height: 360px;
		}
	}
</style>
