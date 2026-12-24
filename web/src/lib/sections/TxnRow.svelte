<script lang="ts">
	import Icon from '#lib/ui/Icon.svelte';
	import { quintOut, popIn, swipeRow } from '#lib/motion.ts';
	import { slide } from 'svelte/transition';
	// One transaction: category circle, name, account line, amount and
	// balance. A dot marks rows not reviewed yet. Click opens it: in place on
	// the phone, in the side panel on the Transactions page. FEATURES §10.
	import { store, M } from '#lib/store.svelte.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import AiLine from './AiLine.svelte';
	import RowPanel from './RowPanel.svelte';

	let { t, onTrip = false, mark = '' }: { t: any; /** The list is of one trip: its badge says nothing new. */ onTrip?: boolean; /** A short word about this row in this list. */ mark?: string } = $props();

	const name = $derived(M.transactionDisplayName(t, store.merchantNames));
	const account = $derived(M.accountChipText(t, store.cardOverviews, store.accountNames));
	const network = $derived(M.cardNetwork(t, store.cardOverviews));
	const isLeg = $derived(!!(t.transferId || t.transferSelf));
	const note = $derived(store.txnNotes[t.id] || '');
	const hasBill = $derived(!!store.linkedIds[t.id]);
	const open = $derived(store.openId === t.id);
	const selected = $derived(!!store.selected[t.id]);
	const pending = $derived(t.status && t.status !== 'settled');
	const sub = $derived(t.category ? `${t.category}${t.subcategory ? ' · ' + t.subcategory : ''}` : '');

	// "MEERA V" → "MEERA"; "A ARJUN" → "ARJUN" (a lone initial is not a name).
	const shortName = (n: string) => n.split(/\s+/).find((w) => w.replace(/\./g, '').length > 1) || n;
	// Who shared a split payment, by first name ("Meera, Riya"; "+2" after three).
	const splitNames = $derived.by(() => {
		const ps: string[] = (t.split?.people ?? []).map((p: any) => shortName(String(p.person || ''))).filter(Boolean);
		if (!ps.length) return '';
		return ps.length > 3 ? ps.slice(0, 3).join(', ') + ` +${ps.length - 3}` : ps.join(', ');
	});
	const splitTitle = $derived((t.split?.people ?? []).map((p: any) => `${p.person}: ₹${M.formatGrouped(p.share)}${p.settled ? ' (paid back)' : ''}`).join('\n'));
	const splitOpen = $derived((t.split?.people ?? []).some((p: any) => !p.settled));

	// A long press on the category circle says which category it is.
	let catTip = $state(false);
	let pressTimer: ReturnType<typeof setTimeout> | undefined;
	let tipTimer: ReturnType<typeof setTimeout> | undefined;
	let longPressed = false;
	const catLabel = $derived(isLeg ? 'Transfer between your accounts' : t.category ? `${t.category}${t.subcategory ? ' › ' + t.subcategory : ''}` : 'No category yet');
	function pressStart() {
		longPressed = false;
		clearTimeout(pressTimer);
		pressTimer = setTimeout(() => {
			longPressed = true;
			catTip = true;
			navigator.vibrate?.(15);
			clearTimeout(tipTimer);
			tipTimer = setTimeout(() => (catTip = false), 1800);
		}, 450);
	}
	function pressEnd() {
		clearTimeout(pressTimer);
	}
	function avatarClick(e: Event) {
		// the click that ends a long press does not also open the row
		if (longPressed) {
			e.stopPropagation();
			longPressed = false;
		}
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

	// The pencil opens the edit panel. It must not also toggle the row.
	function editRow(e: Event) {
		e.stopPropagation();
		store.edit(t.id);
	}

	function toggleOpen() {
		if (store.selectionMode) return toggleSelect();
		if (open && !store.wide) store.closeRow();
		else {
			store.closeRow();
			store.openId = t.id;
		}
	}
	function toggleSelect() {
		const s = { ...store.selected };
		if (s[t.id]) delete s[t.id];
		else s[t.id] = true;
		store.selected = s;
	}
	function keys(e: KeyboardEvent) {
		if (e.target !== e.currentTarget) return;
		const k = e.key;
		// The edit form of this row is open: letters belong to it, not to the row.
		if (store.editId === t.id && k !== 'Escape') return;
		if (e.ctrlKey || e.metaKey || e.altKey) return;
		if (k === 'ArrowRight') store.openId = t.id;
		else if (k === 'ArrowLeft') store.closeRow();
		else if (k === 'F2') store.edit(t.id);
		else if (k === 'i' || k === 'I') store.explain(t.id);
		else if (k === 'r' || k === 'R') store.setReviewed([t.id], !t.tracked);
		else if ((k === 'x' || k === 'X' || k === ' ') && store.selectionMode) toggleSelect();
		else if (k === 'Enter') toggleOpen();
		else if (k === 'Escape' && open) store.closeRow();
		else if (k === 'ArrowDown' || k === 'ArrowUp') {
			const rows = [...document.querySelectorAll<HTMLElement>('[data-row]')];
			const next = rows[rows.indexOf(e.currentTarget as HTMLElement) + (k === 'ArrowDown' ? 1 : -1)];
			next?.focus();
			if (store.wide && next?.dataset.id) store.openId = next.dataset.id;
		} else return;
		e.preventDefault();
	}
</script>

<div
	class="wrap"
	use:swipeRow={{
		right: store.cashewTracks || isLeg ? undefined : { label: t.tracked ? 'Mark new' : 'Reviewed', tone: 'ok', run: () => { const was = t.tracked; store.setReviewed([t.id], !was); store.toast(was ? 'Marked as not reviewed.' : 'Marked as reviewed.', '', undefined, 'review', () => store.setReviewed([t.id], !!was)); } },
		left: { label: 'Edit', tone: 'warn', run: () => store.edit(t.id) }
	}}
>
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
		onclick={toggleOpen}
		onkeydown={keys}
	>
		{#if store.selectionMode}
			<span class="check" class:on={selected} aria-hidden="true"></span>
		{/if}
		<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_static_element_interactions -->
		<span
			class="avw"
			onpointerdown={pressStart}
			onpointerup={pressEnd}
			onpointerleave={pressEnd}
			onpointercancel={pressEnd}
			oncontextmenu={(e) => { if (!store.wide) e.preventDefault(); }}
			onclick={avatarClick}
		>
			<CatAvatar category={isLeg ? '' : t.category} sub={t.subcategory} amount={t.amount} transfer={isLeg} size={store.wide ? 32 : 40} />
			{#if catTip}<span class="cattip" role="status" transition:popIn={{ duration: 160, scale: 0.9 }}>{catLabel}</span>{/if}
		</span>
		<span class="body">
			<span class="r">
				<span class="name">
					{#if !t.tracked && !store.cashewTracks}<span class="new" title="Not reviewed yet"></span>{/if}
					<span class="text">{name}</span>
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
					{#if note}<span class="mark" style="--m: var(--mark-note)" title="Note: {note}">
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 4h14v11l-5 5H5z M14 20v-5h5" /></svg>
						</span>{/if}
					{#if hasBill}<span class="mark" style="--m: var(--mark-bill)" title="Has a bill">
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M7 3h10v18l-2.5-1.6L12 21l-2.5-1.6L7 21z M9.5 8h5 M9.5 11.5h5" /></svg>
						</span>{/if}
					{#if open}<span class="mark pencil" style="--m: var(--dim-1, var(--fg))" role="button" tabindex="0" title="Edit name, category and note" aria-label="Edit this payment"
							onclick={editRow}
							onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); editRow(e); } }}>
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M4 20h4L18.5 9.5a2.1 2.1 0 0 0-3-3L5 17v3zM13.5 7.5l3 3" /></svg>
						</span>{/if}
					{#if t.refundOf !== undefined || t.refundState}<span class="mark" style="--m: var(--mark-refund)" title={t.refundState === 'pending' ? 'Refund pending' : 'Refund'}>
							<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M9 7 4 12l5 5 M4 12h11a5 5 0 0 1 0 10h-2" /></svg>
						</span>{/if}
				</span>
				<span class="amt" class:debit={!isLeg && t.amount < 0} class:credit={!isLeg && t.amount > 0} class:xfer={isLeg}>{M.formatAmount(t)}</span>
			</span>
			<span class="r meta">
				<span class="where">
					{#if network}<NetworkMark {network} size={10} />{/if}
					<BankMark bank={t.bank} size={10} />
					<span class="acct">{account}</span>
					{#if t.refundOf !== undefined}<span class="rfd" title="A refund">↩ refund</span>
					{:else if t.refundState === 'full' || t.refundState === 'partial'}<span class="rfd" title="Refunded ₹{t.refundedAmount}">{t.refundState === 'full' ? 'refunded' : 'part refunded'}</span>
					{:else if t.refundState === 'pending'}<span class="rfd wait" title="A refund is expected">refund due</span>{/if}
					{#if mark}<span class="mark">{mark}</span>{/if}
					{#if t.tripId != null && !onTrip}{@const trip = store.trips.find((x: any) => x.id === t.tripId)}{#if trip}<a class="trip" href="/trips/{trip.id}" title="Trip {trip.name}" onclick={(e) => e.stopPropagation()}><Icon name="plane" size={11} /> {trip.name}</a>{/if}{/if}
					{#if splitNames}<span class="spl" class:open={splitOpen} title={splitTitle}>
							<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="9" cy="8" r="3.2" /><path d="M3 19c.6-3.3 3-5 6-5s5.4 1.7 6 5 M16 5.5a3 3 0 0 1 0 5.6 M18 14.3c1.7.6 2.7 2.2 3 4.7" /></svg>{splitNames}</span>{/if}
					{#if t.recurring}<span class="rec" title="Recurring · {t.recurring.title} · paid">↻ paid</span>{/if}
					{#if sub}<span class="sep cat-wide">·</span><span class="cat cat-wide">{sub}</span>{/if}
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
			{#key t.id + (store.editId ?? '')}
				<RowPanel {t} />
			{/key}
		</div>
	{/if}
</div>

<style>
	.avw { position: relative; display: inline-flex; flex: none; -webkit-touch-callout: none; user-select: none; }
	.cattip { position: absolute; z-index: 5; left: 0; top: calc(100% + 6px); padding: 6px 10px; border-radius: var(--r-md); background: var(--raised); color: var(--fg); box-shadow: 0 6px 18px rgb(0 0 0 / 0.35); font-size: 12px; font-weight: 600; white-space: nowrap; pointer-events: none; }
	.spl { display: inline-flex; align-items: center; gap: 3px; min-width: 0; max-width: 16ch; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; color: var(--dim-1); font-size: 11px; font-weight: 600; }
	.spl.open { color: var(--pending); }
	.spl svg { flex: none; width: 12px; height: 12px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; }
	.row {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 60px;
		padding: 8px 12px;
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
	button.cmark:hover { background: var(--fill-hover); }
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
	.pencil {
		margin-left: 6px;
		cursor: pointer;
		border-radius: var(--r-sm);
	}
	.pencil:hover,
	.pencil:focus-visible {
		opacity: 0.7;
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
	.rec { flex: none; padding: 0 6px; border-radius: var(--r-sm); background: color-mix(in srgb, var(--credit) 14%, transparent); color: var(--credit); font-size: 11px; font-weight: 600; line-height: 1.6; }
	@media (max-width: 899px) { .cat-wide { display: none; } }
	.rfd { flex: none; padding: 0 6px; border-radius: var(--r-sm); background: color-mix(in srgb, var(--mark-refund) 16%, transparent); color: var(--mark-refund); font-size: 11px; font-weight: 600; line-height: 1.6; }
	.rfd.wait { background: color-mix(in srgb, var(--pending) 14%, transparent); color: var(--pending); }
	.mark { flex: none; padding: 0 6px; border-radius: var(--r-sm); background: var(--chip); color: var(--dim-1); font-size: 11px; font-weight: 600; line-height: 1.6; white-space: nowrap; }
	.trip { flex: none; padding: 0 6px; border-radius: var(--r-sm); background: var(--accent-container); color: var(--accent-text); font-size: 11px; font-weight: 600; line-height: 1.6; text-decoration: none; max-width: 120px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
</style>
