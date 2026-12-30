<script lang="ts">
	import { personInitials } from '#lib/split/maths.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { quintOut } from '#lib/motion.ts';
	import { slide } from 'svelte/transition';
	// One transaction: category circle, name, account line, amount and
	// balance. A dot marks rows not reviewed yet. Click opens it: in place on
	// the phone, in the side panel on the Transactions page. FEATURES §10.
	import { store, M } from '#lib/store.svelte.ts';
	import TxnMark from '#lib/ui/TxnMark.svelte';
	import AccountMark from '#lib/ui/AccountMark.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import { isPetrol } from '#lib/vehicles/vehicles.ts';
	import { kindOf } from '#lib/receipts/kinds.ts';
	import AiLine from './AiLine.svelte';
	import RowPanel from './RowPanel.svelte';

	let { t, onTrip = false, mark = '' }: { t: any; /** The list is of one trip: its badge says nothing new. */ onTrip?: boolean; /** A short word about this row in this list. */ mark?: string } = $props();

	const name = $derived(M.transactionDisplayName(t, store.merchantNames));
	const account = $derived(M.accountChipText(t, store.cardOverviews, store.accountNames));
	const network = $derived(M.cardNetwork(t, store.cardOverviews));
	const isLeg = $derived(!!(t.transferId || t.transferSelf));
	const note = $derived(store.noteOf(t));
	const hasBill = $derived(!!store.linkedIds[t.id]);
	/** A petrol bill, a movie or a train ticket has its own icon. */
	const billKind = $derived.by(() => {
		if (!hasBill) return null;
		const all = store.receiptsByTxn[t.id] ?? [];
		if (isPetrol(t, all)) return { label: 'Petrol bill', icon: 'fuel' as const };
		return all.map(kindOf).find((k: any) => k.id !== 'bill') ?? null;
	});
	const open = $derived(store.openId === t.id);
	const selected = $derived(!!store.selected[t.id]);
	const pending = $derived(t.status && t.status !== 'settled');

	// "MEERA V" → "MEERA"; "A ARJUN" → "ARJUN" (a lone initial is not a name).
	const shortName = (n: string) => n.split(/\s+/).find((w) => w.replace(/\./g, '').length > 1) || n;
	// Who shared a split payment, by first name ("Meera, Riya"; "+2" after three).
	const splitNames = $derived.by(() => {
		const ps: string[] = (t.split?.people ?? []).map((p: any) => shortName(String(p.person || ''))).filter(Boolean);
		if (!ps.length) return '';
		return ps.length > 3 ? ps.slice(0, 3).join(', ') + ` +${ps.length - 3}` : ps.join(', ');
	});
	// In the row: small round initials, at most four; a ring when that person has paid back.
	const splitFaces = $derived((t.split?.people ?? []).map((p: any) => ({ ini: personInitials(String(p.person || '')), paid: !!p.settled })));
	const splitTitle = $derived((t.split?.people ?? []).map((p: any) => `${p.person}: ₹${M.formatGrouped(p.share)}${p.settled ? ' (paid back)' : ''}`).join('\n'));
	const splitOpen = $derived((t.split?.people ?? []).some((p: any) => !p.settled));

	/** The page has the bar for ticked payments (a trip has its own way), and the two sides of a transfer stay out. */
	const canTick = $derived(!isLeg && !onTrip);
	// Hold a row (touch) to tick it: the way into "select many". The category stands in words in the row.
	const catLabel = $derived(isLeg ? 'Transfer between your accounts' : t.categoryParts ? t.categoryParts.map((p: any) => p.subcategory || p.category || 'No category').join(', ') : t.category ? `${t.category}${t.subcategory ? ' › ' + t.subcategory : ''}` : 'No category yet');
	let pressTimer: ReturnType<typeof setTimeout> | undefined;
	let held = false;
	let from = { x: 0, y: 0 };
	function pressStart(e: PointerEvent) {
		held = false;
		clearTimeout(pressTimer);
		if (e.pointerType === 'mouse' || !canTick || store.reviewRun) return;
		from = { x: e.clientX, y: e.clientY };
		pressTimer = setTimeout(() => {
			held = true;
			navigator.vibrate?.(15);
			store.tick(t.id);
		}, 450);
	}
	const pressMove = (e: PointerEvent) => { if (Math.hypot(e.clientX - from.x, e.clientY - from.y) > 8) clearTimeout(pressTimer); };
	const pressEnd = () => clearTimeout(pressTimer);
	function clicked(e: MouseEvent) {
		if (held) return void (held = false); // the click that ends the hold
		if (store.selectionMode || ((e.shiftKey || e.ctrlKey || e.metaKey) && canTick)) return !canTick ? undefined : store.tick(t.id, e.shiftKey);
		toggleOpen();
	}

	// With Cashew on: the widget's Cashew mark (Model.cashewMark): in Cashew ✓, waiting or edited (sync arrows),
	// tracked but missing (triangle).
	const SYNC = 'M4 12a8 8 0 0 1 13.7-5.6L20 8.7M20 4v4.7h-4.7M20 12a8 8 0 0 1-13.7 5.6L4 15.3M4 20v-4.7h4.7';
	const cmark = $derived.by(() => {
		if (!store.cashewTracks || isLeg) return null;
		if (t.inCashew === true) return { tone: 'ok', d: 'M7 18a4.5 4.5 0 0 1-.6-9 6 6 0 0 1 11.4 1.6A3.8 3.8 0 0 1 17.5 18zM9 13.2l2 2 4-4', tip: 'In Cashew' };
		if (t.cashewEdited) return { tone: 'wait', d: SYNC, tip: t.cashewEdited === 'changed' ? 'Changed after it went to Cashew: Cashew still has the old rows' : 'Edited: the next sync sends the change' };
		if (t.cashewMissing) return { tone: 'bad', d: 'M12 4 2.5 20h19zM12 10v4.5M12 17.2v.3', tip: 'Cashew does not have it: the widget check sends it again' };
		if (!t.tracked) return { tone: 'wait', d: SYNC, tip: 'Not in Cashew yet: the next sync sends it' };
		return null;
	});

	function toggleOpen() {
		if (store.selectionMode) return !canTick ? undefined : store.tick(t.id);
		if (open && !store.wide) store.closeRow();
		else {
			store.closeRow();
			store.openId = t.id;
		}
	}
	function keys(e: KeyboardEvent) {
		if (e.target !== e.currentTarget) return;
		const k = e.key;
		// The panel is about to take the focus: what you type now is for its field, not for the row.
		if (store.want?.id === t.id && k !== 'Escape') return;
		if (e.ctrlKey || e.metaKey || e.altKey) return;
		if (e.shiftKey && (k === 'ArrowDown' || k === 'ArrowUp') && canTick && !store.selected[t.id]) store.tick(t.id);
		if ((k === 'ArrowRight' || k === 'Enter') && open && !store.selectionMode) {
			// Into the open panel; Esc there comes back here.
			const row = e.currentTarget as HTMLElement;
			const panel = store.wide ? document.querySelector('.panel.side') : row.closest('.wrap')?.querySelector('.panel');
			panel?.querySelector<HTMLElement>('.head button, dl.facts button')?.focus();
		} else if (k === 'ArrowRight') store.openId = t.id;
		else if (k === 'ArrowLeft') store.closeRow();
		else if (k === 'F2') store.edit(t.id);
		else if (k === 'c' || k === 'C') store.edit(t.id, 'category');
		else if (k === 'n' || k === 'N') store.edit(t.id, 'note');
		else if ((k === 'b' || k === 'B') && store.receiptByTxn[t.id]) store.openViewer(store.receiptByTxn[t.id].id);
		else if (k === 'i' || k === 'I') store.explain(t.id);
		else if (k === 'r' || k === 'R') void store.toggleReviewed(t);
		else if ((k === 'x' || k === 'X' || (k === ' ' && store.selectionMode)) && canTick) store.tick(t.id);
		else if (k === 'Enter') toggleOpen();
		else if (k === 'Escape' && store.selectionMode) store.endSelect();
		else if (k === 'Escape' && open) store.closeRow();
		else if (k === 'ArrowDown' || k === 'ArrowUp') {
			const rows = [...document.querySelectorAll<HTMLElement>('[data-row]')];
			const next = rows[rows.indexOf(e.currentTarget as HTMLElement) + (k === 'ArrowDown' ? 1 : -1)];
			next?.focus();
			if (e.shiftKey && canTick && next?.dataset.id && !next.dataset.id.includes('>') && !next.dataset.id.startsWith('self:')) { if (!store.selected[next.dataset.id]) store.tick(next.dataset.id); }
			else if (store.wide && next?.dataset.id && !store.selectionMode) store.openId = next.dataset.id;
		} else return;
		e.preventDefault();
	}
</script>

<div class="wrap">
	<div
		class="row"
		class:arrive={store.fresh.has(t.id)}
		class:selected
		class:current={open && store.wide}
		class:closed={t.accountClosed}
		class:compact={store.wide}
		data-row
		data-id={t.id}
		role="button"
		tabindex="0"
		aria-expanded={open}
		onclick={clicked}
		onpointerdown={pressStart}
		onpointermove={pressMove}
		onpointerup={pressEnd}
		onpointerleave={pressEnd}
		onpointercancel={pressEnd}
		oncontextmenu={(e) => { if (!store.wide) e.preventDefault(); }}
		onkeydown={keys}
	>
		<span class="avw" title={catLabel}>
			{#if store.selectionMode && canTick}<span class="check" class:on={selected}><span class="sr">{selected ? 'Ticked' : 'Not ticked'}</span></span>
			{:else}
				<CatAvatar category={isLeg ? '' : t.category} sub={t.subcategory} amount={t.amount} transfer={isLeg} parts={t.categoryParts} size={store.wide ? 32 : 36} />
				<!-- A mouse finds the tick box in place of the icon. X does it by keyboard. -->
				{#if store.wide && canTick}<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions --><span class="check hover" title="Tick (X)" onclick={(e) => { e.stopPropagation(); store.tick(t.id, e.shiftKey); }}></span>{/if}
			{/if}
		</span>
		<span class="body">
			<span class="r">
				<span class="name">
					{#if !t.tracked && !store.cashewTracks}<span class="new" title="Not reviewed yet"><span class="sr">Not reviewed yet</span></span>{/if}
					<span class="text">{name}</span>
					{#if store.isNew(t)}<span class="tag added" title="A fetch added it in the last 30 minutes">New</span>{/if}
					{#if cmark}{#if cmark.tone === 'ok'}<span class="cmark ok" title={cmark.tip}>
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d={cmark.d} /></svg>
						</span>{:else}<button
							type="button"
							class="cmark {cmark.tone}"
							class:spin={cmark.tone === 'wait'}
							class:busy={store.cashewSyncing === t.id || store.cashewSyncing === ''}
							title="{cmark.tip}. Click to send it now"
							aria-label="Send this payment to Cashew"
							onclick={(e) => { e.stopPropagation(); store.cashewSync(t.id); }}
						>
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d={cmark.d} /></svg>
						</button>{/if}{/if}
					{#if t.ai && !isLeg}<span class="mark" style="--m: var(--accent-text)" title={t.ai.change ? `The AI suggests ${t.ai.category}: ${t.ai.reason}` : `Category by AI: ${t.ai.reason}`}>
							<svg viewBox="0 0 24 24" aria-label="AI"><path d="M10 15a2 2 0 0 0-1.4-1.4L2.5 12l6.1-1.6A2 2 0 0 0 10 9l1.6-6.1L13.2 9a2 2 0 0 0 1.4 1.4l6.1 1.6-6.1 1.6a2 2 0 0 0-1.4 1.4l-1.6 6.1z" /></svg>
						</span>{/if}
					{#if billKind}<span class="mark kind" title="Has a {billKind.label.toLowerCase()}"><Icon name={billKind.icon} size={15} /><span class="sr">Has a {billKind.label.toLowerCase()}</span></span>{/if}
					{#if note || (hasBill && !billKind)}{@const says = [hasBill && !billKind ? 'Has a bill' : '', note ? `Note: ${note}` : ''].filter(Boolean).join('\n')}<span class="mark" title={says}>
							<TxnMark kind={note && hasBill && !billKind ? 'both' : note ? 'note' : 'bill'} /><span class="sr">{says}</span>
						</span>{/if}
					{#if t.refundOf !== undefined || t.refundState}<span class="mark" style="--m: var(--mark-refund)" title={t.refundState === 'pending' ? 'Refund pending' : 'Refund'}>
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 7 4 12l5 5 M4 12h11a5 5 0 0 1 0 10h-2" /></svg>
						</span>{/if}
				</span>
				<span class="amt" class:debit={!isLeg && t.amount < 0} class:credit={!isLeg && t.amount > 0} class:xfer={isLeg}>{M.formatAmount(t.fuelBack ? { ...t, amount: t.amount + t.fuelBack } : t)}</span>
			</span>
			<span class="r meta">
				<span class="where">
					{#if !isLeg}{#if !t.category && store.wide && !store.selectionMode}<button type="button" class="cat set" tabindex="-1" onclick={(e) => { e.stopPropagation(); store.edit(t.id, 'category'); }}>Set category</button>{:else if store.wide}<span class="cat">{t.category}{#if t.categoryParts}<span class="part">{' · '}{t.categoryParts.length} categories</span>{:else if t.subcategory}<span class="part">{' · '}{t.subcategory}</span>{/if}</span>{:else}<span class="sr">{catLabel}</span>{/if}{#if store.wide && t.category || store.wide && !store.selectionMode}<span class="sep">·</span>{/if}{/if}
					<span class="acct"><AccountMark card={t.accountType === 'credit'} bank={t.bank} last4={t.last4} {network} text={store.wide || !t.last4 ? account : ''} /></span>
					{#if t.refundOf !== undefined}<span class="rfd" title="A refund">↩ refund</span>
					{:else if t.refundState === 'full' || t.refundState === 'partial'}<span class="rfd" title="Refunded ₹{t.refundedAmount}">{t.refundState === 'full' ? 'refunded' : 'part refunded'}</span>
					{:else if t.refundMaybe}<span class="rfd wait" title="Open it to answer">refund?</span>
					{:else if t.refundState === 'pending'}<span class="rfd wait" title="A refund is expected">refund due</span>{/if}
					{#if mark}<span class="mark">{mark}</span>{/if}
					{#if t.tripId != null && !onTrip}{@const trip = store.trips.find((x: any) => x.id === t.tripId)}{#if trip}<a class="trip" href="/trips/{trip.id}" title="Trip {trip.name}" onclick={(e) => e.stopPropagation()}><Icon name="plane" size={11} /> {trip.name}</a>{/if}{/if}
					{#if splitNames}<span class="spl" class:open={splitOpen} title={splitTitle}>
							<span class="sr">Split with {splitNames}</span>{#each splitFaces.slice(0, splitFaces.length > 3 ? 2 : 3) as f, i (i)}<i class="face" class:paid={f.paid} aria-hidden="true">{f.ini}</i>{/each}{#if splitFaces.length > 3}<i class="more" aria-hidden="true">+{splitFaces.length - 2}</i>{/if}</span>{/if}
					{#if t.recurring}<span class="rec" title="Recurring · {t.recurring.title} · paid">↻ paid</span>{/if}
					{#if t.accountClosed}<span class="tag">closed card</span>{/if}
					{#if t.dupeOf}<span class="tag dup" title="Looks like a copy of another row. Open it to check.">dup?</span>{/if}
					{#if t.locked}<span class="lockmark" title="Locked: the running balance was checked, and a fetch leaves this row alone" aria-label="Locked">
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 11h12v9H6z M8.5 11V8a3.5 3.5 0 0 1 7 0v3" /></svg>
						</span>{/if}
				</span>
				{#if t.balance != null}<span class="bal">₹{M.formatGrouped(t.balance)}</span>{/if}
			</span>
		</span>
	</div>

	{#if t.ai && store.filter.ai === 'only' && !(open && !store.wide)}<AiLine {t} inRow />{/if}
	{#if open && !store.wide}
		<div transition:slide={{ duration: 280, easing: quintOut }}>
			{#key t.id}<RowPanel {t} />{/key}
		</div>
	{/if}
</div>

<style>
	.avw { position: relative; display: grid; place-items: center; flex: none; width: 36px; height: 36px; }
	.row.compact .avw { width: 32px; height: 32px; }
	.row { -webkit-touch-callout: none; }
	@media (pointer: coarse) { .row { user-select: none; } }
	.check.hover { position: absolute; inset: 0; margin: auto; box-shadow: 0 0 0 8px var(--surface); background: var(--surface); opacity: 0; }
	.check.hover::before { content: ''; position: absolute; inset: -10px; }
	@media (hover: hover) { .avw:hover .check.hover { opacity: 1; } }
	.spl { display: inline-flex; align-items: center; gap: 3px; min-width: 0; max-width: 16ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--dim-1); font-size: 11px; font-weight: 600; }
	.spl.open { color: var(--pending); }
	.spl { gap: 0; max-width: none; overflow: visible; }
	.spl { display: inline-flex; align-items: center; flex: none; }
	.spl .face { flex: none; display: inline-grid; place-items: center; box-sizing: border-box; width: 20px; height: 20px; aspect-ratio: 1; border-radius: 50%; background: color-mix(in srgb, var(--fg) 14%, var(--bg)); box-shadow: 0 0 0 2px var(--bg); font-style: normal; font-size: 8px; line-height: 1; font-weight: 700; letter-spacing: 0; color: var(--dim-1); overflow: hidden; }
	.spl .face + .face { margin-left: -5px; }
	.spl .face.paid { background: color-mix(in srgb, var(--pending) 30%, var(--bg)); color: var(--pending); }
	.spl .more { font-style: normal; margin-left: 4px; font-size: 11px; color: var(--dim-1); }
	.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip: rect(0 0 0 0); white-space: nowrap; }
	/* Under the status line when a link brings it to the top (phone). */
	.row { scroll-margin-top: calc(72px + env(safe-area-inset-top)); }
	.row {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 56px;
		padding: 6px 9px;
		border-radius: var(--r-lg);
		cursor: pointer;
		outline-offset: -2px;
		transition: background-color 120ms var(--ease);
	}
	@media (hover: hover) {
		.row:hover {
			background: var(--fill-hover);
		}
	}
	.row:active {
		background: var(--fill-pressed);
	}
	.row.selected,
	.row.current {
		background: var(--row-selected);
	}
	.row.closed {
		opacity: 0.55;
	}
	.lockmark {
		display: inline-flex;
		color: var(--dim-3);
	}
	.lockmark svg {
		width: 11px;
		height: 11px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2.2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.check {
		width: 20px;
		height: 20px;
		flex: none;
		border-radius: var(--r-sm);
		border: 2px solid var(--dim-3);
		display: grid;
		place-items: center;
	}
	.check.on {
		background: var(--accent);
		border-color: var(--accent);
	}
	.check.on::after {
		content: '';
		width: 5px;
		height: 10px;
		border: solid var(--on-accent);
		border-width: 0 2px 2px 0;
		transform: translateY(-1px) rotate(45deg);
	}
	.body {
		flex: 1;
		min-width: 0;
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		gap: 3px;
	}
	.r {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
	}
	.r > :first-child {
		flex: 1;
		min-width: 0;
	}
	.name {
		display: flex;
		align-items: center;
		gap: 6px;
		font-size: 15px;
		font-weight: 600;
	}
	.text {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.cmark { flex: none; display: inline-grid; place-items: center; width: 14px; height: 14px; }
	.cmark svg { width: 13px; height: 13px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }
	.cmark.ok { color: var(--credit); }
	button.cmark { padding: 0; border: 0; background: none; cursor: pointer; border-radius: var(--r-sm); }
	button.cmark::after { content: ''; position: absolute; inset: -10px; }
	button.cmark { position: relative; }
	@media (hover: hover) { button.cmark:hover { background: var(--fill-hover); } }
	@media (prefers-reduced-motion: no-preference) { .cmark.busy svg { animation: cm-spin 900ms linear infinite; } }
	@keyframes cm-spin { to { transform: rotate(360deg); } }
	/* waiting: the arrows turn once when the row appears, then rest (secondary action, not a spinner) */
	@media (prefers-reduced-motion: no-preference) { .cmark.spin svg { animation: cm-turn 700ms var(--ease-out) 1; } }
	@keyframes cm-turn { from { transform: rotate(-180deg); } }
	.cmark.wait { color: var(--pending); }
	.cmark.bad { color: var(--debit); }
	.new {
		flex: none;
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--accent);
	}
	.mark {
		flex: none;
		display: grid;
		place-items: center;
	}
	.mark svg {
		width: 15px;
		height: 15px;
		fill: none;
		stroke: var(--m);
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.amt {
		flex: none;
		font-size: 15px;
		font-weight: 700;
		white-space: nowrap;
	}
	.amt.xfer {
		color: var(--dim-1);
	}
	.meta {
		font-size: 13px;
		color: var(--dim-2);
	}
	.where {
		display: flex;
		align-items: center;
		gap: 5px;
		white-space: nowrap;
		overflow: hidden;
		min-width: 0;
	}
	.acct {
		flex: none;
	}
	.cat {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.sep {
		opacity: 0.6;
	}
	.tag {
		font-size: 11px;
		font-weight: 700;
		padding: 1px 7px;
		border-radius: var(--r-sm);
		background: color-mix(in srgb, var(--pending) 18%, transparent);
		color: var(--pending);
	}
	.tag.added {
		flex: none;
		background: color-mix(in srgb, var(--accent) 20%, transparent);
		color: var(--accent-text);
	}
	.bal {
		flex: none;
		font-size: 12px;
		color: var(--dim-3);
	}
	/* Desktop: 44px rows, so a screen holds about twice as many. */
	.row.compact {
		min-height: 44px;
		padding: 4px 10px;
		gap: 10px;
		border-radius: var(--r-md);
	}
	.row.compact .body {
		gap: 0;
	}
	.row.compact .name,
	.row.compact .amt {
		font-size: 14px;
	}
	.row.compact .meta {
		font-size: 12px;
	}
	.row.compact .amt {
		min-width: 96px;
		text-align: right;
	}
	.row.compact .bal {
		min-width: 96px;
		text-align: right;
	}
	/* A very big screen: one line, in columns. The list keeps its width, so a name and its amount stay near. */
	@media (min-width: 1680px) {
		@container payments (min-width: 700px) {
			.row.compact { min-height: 36px; padding-block: 2px; }
			.row.compact .avw { height: 30px; }
			.row.compact .body { display: flex; align-items: center; gap: 12px; }
			.row.compact .r { display: contents; }
			.row.compact .name { order: 1; flex: 1.15 1 0; min-width: 0; }
			.row.compact .where { order: 2; flex: 1 1 0; min-width: 0; font-size: 12px; color: var(--dim-2); }
			.row.compact .cat, .row.compact .cat.set { flex: 0 0 44%; text-align: left; justify-content: flex-start; }
			.row.compact .sep { display: none; }
			.row.compact .amt { order: 3; min-width: 92px; }
			.row.compact .bal { order: 4; width: 92px; }
			/* A card has no balance: its amount stays in the column. */
			.row.compact .body:not(:has(.bal)) .amt { margin-right: 104px; }
		}
	}
	.rec { flex: none; padding: 0 6px; border-radius: var(--r-sm); background: color-mix(in srgb, var(--credit) 14%, transparent); color: var(--credit); font-size: 11px; font-weight: 600; line-height: 1.6; }
	.cat.set { flex: none; color: var(--pending); font: inherit; font-weight: 600; }
	@media (hover: hover) { button.cat.set:hover { text-decoration: underline; } }
	.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
	.rfd { flex: none; padding: 0 6px; border-radius: var(--r-sm); background: color-mix(in srgb, var(--mark-refund) 16%, transparent); color: var(--mark-refund); font-size: 11px; font-weight: 600; line-height: 1.6; }
	.rfd.wait { background: color-mix(in srgb, var(--pending) 14%, transparent); color: var(--pending); }
	.mark { flex: none; padding: 0 6px; border-radius: var(--r-sm); background: var(--chip); color: var(--dim-1); font-size: 11px; font-weight: 600; line-height: 1.6; white-space: nowrap; }
	/* The marks after the name: small squares, as in the widget. */
	.name > .mark { width: 24px; height: 22px; padding: 0; }
	.name > .kind { color: var(--mark-bill); }
	.name > .kind :global(svg) { width: 15px; height: 15px; stroke: currentColor; }
	/* A small link inside a row is easy to hit by accident: on touch the tap opens the payment, which has the trip. */
	@media (pointer: coarse) { .trip { pointer-events: none; } }
	.trip :global(svg) { display: inline-block; vertical-align: -1px; }
	.trip { flex: none; padding: 0 6px; border-radius: var(--r-sm); background: var(--accent-container); color: var(--accent-text); font-size: 11px; font-weight: 600; line-height: 1.6; text-decoration: none; max-width: 120px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	/* The trip name gives way first, so the split faces always show whole. */
	.where .trip { flex: 0 1 auto; min-width: 4ch; }
	.where .spl { flex: none; padding-left: 2px; }
</style>
