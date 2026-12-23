<script lang="ts">
	// The bill viewer: the whole screen for one bill. Laptop: the photo on the
	// left (zoom, resize, collapse) and the bill on the right; each side scrolls
	// alone. Phone: one side at a time, with Bill | Photo tabs.
	import { onMount, untrack } from 'svelte';
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { holdConfirm } from '#lib/motion.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import LinkPicker from './LinkPicker.svelte';
	import BillEditor from './BillEditor.svelte';
	import BillBoard from './BillBoard.svelte';
	import BillSlip from './BillSlip.svelte';
	import BillReceipt from './BillReceipt.svelte';
	import { draftReceipt, receiptCommands, receiptNotes, rowsFromItems, slipLines, type BillRow } from './bill-lines';

	let editing = $state(false);
	const receipt = $derived<any>(store.receipts.find((r: any) => r.id === store.viewerId));
	const txn = $derived(receipt?.transactionId ? store.transactions.find((t: any) => t.id === receipt.transactionId) : null);
	const items = $derived<any[]>(receipt?.items ?? []);
	const hasPhoto = $derived(!!receipt && (!!receipt.storedPath || !!receipt.imageSaved));
	const stateText: Record<string, string> = { unmatched: 'To link', linked: 'Linked', cash: 'Paid in cash', ignored: 'Not a bill' };
	const billCat = $derived(receipt?.category?.category ? receipt.category : null);
	const catDiffers = $derived(!!(txn && billCat && (txn.category !== billCat.category || (txn.subcategory || '') !== (billCat.subcategory || ''))));
	const canSplit = $derived(!!txn && txn.amount < 0 && !txn.split);
	const notes = $derived(receipt ? receiptNotes(receipt, !slipLines(receipt).empty && !editing) : []);
	const title = $derived(receipt?.merchant || (txn ? M.transactionDisplayName(txn, store.merchantNames) : '') || 'Receipt');
	const clock = (n: number | null | undefined) => (n == null ? '–' : '₹' + M.formatGrouped(Math.abs(Number(n))));

	// ---- layout: saved on this device ----
	const KEY = 'pw.billviewer';
	const saved = (() => {
		try {
			return JSON.parse(localStorage.getItem(KEY) ?? '{}');
		} catch {
			return {};
		}
	})();
	let paneW = $state<number>(Math.min(900, Math.max(260, Number(saved.w) || 420)));
	let folded = $state<boolean>(!!saved.folded);
	let tab = $state<'bill' | 'photo'>('bill');
	$effect(() => {
		localStorage.setItem(KEY, JSON.stringify({ w: Math.round(paneW), folded }));
	});
	function drag(e: PointerEvent) {
		const el = e.currentTarget as HTMLElement;
		el.setPointerCapture(e.pointerId);
		const x0 = e.clientX;
		const w0 = paneW;
		const move = (m: PointerEvent) => (paneW = Math.min(Math.max(260, w0 + m.clientX - x0), Math.max(300, innerWidth - 420)));
		const up = () => {
			el.removeEventListener('pointermove', move);
			el.removeEventListener('pointerup', up);
		};
		el.addEventListener('pointermove', move);
		el.addEventListener('pointerup', up);
	}

	// ---- photo zoom: buttons, wheel with Ctrl, two-finger pinch ----
	let zoom = $state(1);
	const clamp = (z: number) => Math.min(6, Math.max(1, Math.round(z * 100) / 100));
	const pointers = new Map<number, { x: number; y: number }>();
	let pinch0 = 0;
	let zoom0 = 1;
	const dist = () => {
		const [a, b] = [...pointers.values()];
		return Math.hypot(a.x - b.x, a.y - b.y);
	};
	function pdown(e: PointerEvent) {
		pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
		if (pointers.size === 2) {
			pinch0 = dist();
			zoom0 = zoom;
		}
	}
	function pmove(e: PointerEvent) {
		if (!pointers.has(e.pointerId)) return;
		pointers.set(e.pointerId, { x: e.clientX, y: e.clientY });
		if (pointers.size === 2 && pinch0 > 0) zoom = clamp((zoom0 * dist()) / pinch0);
	}
	const pup = (e: PointerEvent) => pointers.delete(e.pointerId);
	function wheel(e: WheelEvent) {
		if (!e.ctrlKey) return;
		e.preventDefault();
		zoom = clamp(zoom * (e.deltaY < 0 ? 1.15 : 1 / 1.15));
	}

	// ---- tools ----
	// Receipt (the printed look) or Table (split and categories); kept on this device.
	let view = $state<'receipt' | 'table'>(localStorage.getItem('pw.billview') === 'table' ? 'table' : 'receipt');
	const setView = (v: 'receipt' | 'table') => {
		view = v;
		localStorage.setItem('pw.billview', v);
	};
	let linking = $state(false);
	let rows = $state<BillRow[]>([]);
	let head = $state({ merchant: '', date: '', total: '' });
	// While editing, the receipt below follows the typed numbers.
	const draft = $derived(editing && receipt ? draftReceipt(receipt, rows, head) : receipt);
	function startEdit() {
		rows = rowsFromItems(receipt.items ?? []);
		if (rows.length === 0) rows = [{ d: '', q: '', p: '' }];
		head = { merchant: receipt.merchant ?? '', date: receipt.date ?? '', total: String(receipt.total ?? '') };
		editing = true;
		tab = 'bill';
	}
	async function saveEdit() {
		const before = { merchant: receipt.merchant ?? '', date: receipt.date ?? '', total: String(receipt.total ?? '') };
		const cmds = receiptCommands(receipt.id, rowsFromItems(receipt.items ?? []), rows, before, head);
		const list = rows.filter((r) => r.d.trim()).map((r, i) => ({ line: r.line ?? 1000 + i, description: r.d.trim(), qty: r.q === '' ? null : Number(r.q), amount: r.p === '' ? null : Number(r.p) }));
		await store.saveReceiptItems(receipt.id, cmds, list, { merchant: head.merchant, date: head.date, total: Number(head.total) || receipt.total });
		editing = false;
	}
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
	function recalc() {
		store.write(['receipt-balance', receipt.id]);
		store.toast('Checking the sums…');
	}
	function remove() {
		store.removeReceipt(receipt.id);
		close();
	}
	let more = $state(false);
	// Photo info: size, camera and time taken (read on the server from the photo).
	let info = $state<{ mime: string; bytes: number; width: number | null; height: number | null; taken: string | null; camera: string | null } | null>(null);
	let showInfo = $state(false);
	async function toggleInfo() {
		showInfo = !showInfo;
		if (showInfo && !info) info = await fetch(store.photoUrl(receipt.id) + '/info', { credentials: 'same-origin' }).then((r) => (r.ok ? r.json() : null)).catch(() => null);
	}
	const kb = (n: number) => (n >= 1048576 ? (n / 1048576).toFixed(1) + ' MB' : Math.max(1, Math.round(n / 1024)) + ' KB');

	// ---- open and close: Back closes the viewer ----
	let pushed = false;
	function close() {
		if (pushed) {
			pushed = false;
			history.back();
		} else store.closeViewer();
	}
	onMount(() => {
		history.pushState({ billViewer: true }, '');
		pushed = true;
		const pop = () => {
			pushed = false;
			store.closeViewer();
		};
		addEventListener('popstate', pop);
		return () => removeEventListener('popstate', pop);
	});
	function keys(e: KeyboardEvent) {
		if (e.key === 'Escape' && !linking && !(e.target as HTMLElement)?.closest('input,textarea,select')) close();
	}
	// A bill that is gone (removed elsewhere) closes the viewer.
	$effect(() => {
		if (!receipt && store.snap) untrack(() => store.closeViewer());
	});
	const wide = $derived(store.wide);
</script>

<svelte:window onkeydown={keys} />

{#if receipt}
	<div class="viewer" role="dialog" aria-modal="true" aria-label="Bill viewer" class:wide>
		<header class="top">
			<button class="back hit" aria-label="Close the bill" onclick={close}><Icon name="left" /></button>
			<div class="ttl">
				<h2>{title}</h2>
				<span class="sub">
					{items.length} item{items.length === 1 ? '' : 's'}{receipt.date ? ' · ' + M.formatDate(receipt.date) : ''}{receipt.time ? ' · ' + M.formatClock(receipt.time) : ''}{receipt.platform ? ' · ' + receipt.platform : ''}
				</span>
			</div>
			<div class="tot">
				<span class="num big">{clock(receipt.total)}</span>
				<span class="state s-{receipt.state}">{stateText[receipt.state] ?? receipt.state}</span>
			</div>
			{#if wide}<button class="x hit" aria-label="Close" onclick={close}><Icon name="close" /></button>{/if}
		</header>

		{#if !wide && hasPhoto}
			<div class="tabs" role="tablist">
				<button role="tab" aria-selected={tab === 'bill'} class:on={tab === 'bill'} onclick={() => (tab = 'bill')}>Bill</button>
				<button role="tab" aria-selected={tab === 'photo'} class:on={tab === 'photo'} onclick={() => (tab = 'photo')}>Photo</button>
			</div>
		{/if}

		<div class="panes" class:folded style="--pw: {folded ? 44 : paneW}px">
			{#if hasPhoto && (wide || tab === 'photo')}
				<section class="photo-pane" aria-label="Photo of the bill">
					{#if wide && folded}
						<button class="rail" aria-label="Show the photo" title="Show the photo" onclick={() => (folded = false)}><Icon name="right" size={18} /></button>
					{:else}
						<div class="zbar">
							<button class="z" aria-label="Zoom out" onclick={() => (zoom = clamp(zoom / 1.25))} disabled={zoom <= 1}>−</button>
							<button class="z fit" onclick={() => (zoom = 1)}>{Math.round(zoom * 100)}%</button>
							<button class="z" aria-label="Zoom in" onclick={() => (zoom = clamp(zoom * 1.25))} disabled={zoom >= 6}>+</button>
							<span class="sp"></span>
							{#if wide}<button class="z" aria-label="Hide the photo" title="Hide the photo: more room for the bill" onclick={() => (folded = true)}><Icon name="left" size={16} /></button>{/if}
						</div>
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<div class="scroll photo" onpointerdown={pdown} onpointermove={pmove} onpointerup={pup} onpointercancel={pup} onwheel={wheel}>
							<img src={store.photoUrl(receipt.id)} alt="The bill" style="width:{zoom * 100}%" draggable="false" />
						</div>
					{/if}
				</section>
				{#if wide && !folded}<div class="grip" role="separator" aria-orientation="vertical" aria-label="Resize the photo" onpointerdown={drag}></div>{/if}
			{/if}

			{#if wide || tab === 'bill' || !hasPhoto}
				<section class="bill-pane" aria-label="The bill">
					<div class="tools" role="toolbar" aria-label="Bill tools">
						{#if receipt.state === 'linked'}
							<button class="tool" onclick={() => store.unlinkReceipt(receipt.id)}>Unlink</button>
						{:else}
							<button class="tool primary" aria-pressed={linking} onclick={() => (linking = !linking)}>Link</button>
						{/if}
						{#if canSplit}<button class="tool" onclick={() => { const id = txn.id; close(); setTimeout(() => goto(`/split/${id}`), 60); }}>Split</button>{/if}
						<button class="tool" aria-pressed={editing} onclick={() => (editing ? (editing = false) : startEdit())}>{editing ? 'Done' : 'Products'}</button>
						<button class="tool" onclick={recalc}>Recalculate</button>
						{#if !wide}
							<button class="tool" aria-expanded={more} onclick={() => (more = !more)}>More</button>
						{/if}
						{#if wide || more}
							{#if hasPhoto}<button class="tool" aria-pressed={showInfo} onclick={toggleInfo}>Photo info</button>{/if}
							{#if hasPhoto && items.length}<button class="tool" disabled={store.cropping} onclick={() => store.recropPhotos(receipt.id)}>{store.cropping ? 'Cropping…' : 'Re-crop product photos'}</button>{/if}
							{#if receipt.state !== 'cash'}<button class="tool" onclick={() => store.receiptCash(receipt.id)}>Paid in cash</button>{/if}
							{#if receipt.state !== 'ignored'}<button class="tool" onclick={() => store.receiptIgnore(receipt.id)}>Not a bill</button>{/if}
							{#if receipt.imageSaved !== false}<button class="tool" onclick={readAgain}>{rereadArmed ? 'Click again: edits are replaced' : 'Read again'}</button>{/if}
							<button class="tool danger" use:holdConfirm={{ onConfirm: remove }}>Hold to delete</button>
						{/if}
					</div>

					<div class="scroll body">
						{#if showInfo}
							<dl class="facts info">
								{#if info}
									<dt>Taken</dt><dd>{info.taken ?? 'Not in the photo'}</dd>
									<dt>Camera</dt><dd>{info.camera ?? 'Not in the photo'}</dd>
									<dt>Size</dt><dd>{info.width && info.height ? `${info.width} × ${info.height} · ` : ''}{kb(info.bytes)}</dd>
									<dt>Type</dt><dd>{info.mime}</dd>
								{:else}
									<dt>Photo</dt><dd>Could not read the photo info</dd>
								{/if}
							</dl>
						{/if}
						{#if linking}
							<LinkPicker {receipt} oncancel={() => (linking = false)} onpick={(id) => { store.linkReceipt(receipt.id, id); linking = false; }} />
						{/if}

						{#if billCat}
							<div class="cat">
								<span class="chip">{billCat.category}{billCat.subcategory ? ' › ' + billCat.subcategory : ''}{#if !txn}<em> (suggested)</em>{/if}</span>
								{#if catDiffers}
									<button class="mini" onclick={() => store.setCategory(txn, billCat.category, billCat.subcategory ?? '', false)}>Use on the payment</button>
								{/if}
							</div>
						{/if}
						{#if canSplit && items.length}
							<a class="friends" href="/split/{txn.id}" onclick={close}>Split with friends</a>
						{/if}

						{#if editing}
							<div class="head-fields">
								<label><span>Shop</span><input bind:value={head.merchant} placeholder="Shop name" /></label>
								<label><span>Date</span><input type="date" bind:value={head.date} /></label>
								<label><span>Total</span><input class="num" bind:value={head.total} inputmode="decimal" /></label>
							</div>
							<BillEditor bind:rows target={Number(head.total) || null} saveLabel="Save changes" onsave={saveEdit} ondone={() => (editing = false)} oncancel={() => (editing = false)} />
							<BillReceipt receipt={draft} {txn} />
						{:else if view === 'receipt' && (items.length || !slipLines(receipt).empty)}
							<BillReceipt {receipt} {txn} ontoggle={() => setView('table')} toggleLabel="Show the table: split and categories" />
						{:else if items.length || txn}
							{#if items.length}<button class="mini" onclick={() => setView('receipt')}>Receipt view</button>{/if}
							<BillBoard {receipt} txn={txn ?? null} />
						{:else if !slipLines(receipt).empty}
							<BillSlip {receipt} />
						{:else}
							<p class="empty">No items on this bill yet. Press Products to type them.</p>
						{/if}

						<dl class="facts">
							<dt>Items</dt><dd class="num">{items.length}</dd>
							{#if receipt.paymentMethod}<dt>Paid by</dt><dd>{receipt.paymentMethod}</dd>{/if}
							{#if txn}<dt>Payment</dt><dd>{M.transactionDisplayName(txn, store.merchantNames)} · {M.formatDate(txn.date)}</dd>{/if}
						</dl>
						{#if notes.length}
							<ul class="warn">{#each notes as w, i (i)}<li>{w}</li>{/each}</ul>
						{/if}
					</div>
				</section>
			{/if}
		</div>
	</div>
{/if}

<style>
	.viewer {
		position: fixed;
		inset: 0;
		z-index: 80;
		display: grid;
		grid-template-rows: auto auto minmax(0, 1fr);
		background: var(--bg);
		color: var(--fg);
		height: 100dvh;
		padding-bottom: env(safe-area-inset-bottom);
	}
	.top {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 10px 14px;
		padding-top: max(10px, env(safe-area-inset-top));
		border-bottom: 1px solid var(--line, rgb(127 127 127 / 0.2));
	}
	.hit {
		width: 40px;
		height: 40px;
		border-radius: var(--r-md);
		display: grid;
		place-items: center;
		color: var(--dim-1);
	}
	.hit:hover {
		background: var(--fill-hover);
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
	.tabs {
		display: grid;
		grid-template-columns: 1fr 1fr;
		border-bottom: 1px solid var(--line, rgb(127 127 127 / 0.2));
	}
	.tabs button {
		min-height: 44px;
		font-weight: 600;
		color: var(--dim-2);
		border-bottom: 2px solid transparent;
	}
	.tabs button.on {
		color: var(--accent-text);
		border-bottom-color: var(--accent);
	}
	.panes {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		min-height: 0;
	}
	.wide .panes {
		grid-template-columns: var(--pw) 8px minmax(0, 1fr);
	}
	.wide .panes:not(:has(.grip)) {
		grid-template-columns: var(--pw) minmax(0, 1fr);
	}
	.photo-pane,
	.bill-pane {
		display: grid;
		grid-template-rows: auto minmax(0, 1fr);
		min-height: 0;
		min-width: 0;
	}
	.bill-pane {
		grid-template-rows: auto minmax(0, 1fr);
	}
	.scroll {
		overflow: auto;
		min-height: 0;
		overscroll-behavior: contain;
	}
	.photo {
		touch-action: pan-x pan-y;
		background: var(--sunken);
		margin: 0 8px 8px;
		border-radius: var(--r-md);
	}
	.photo img {
		display: block;
		max-width: none;
		user-select: none;
	}
	.zbar {
		display: flex;
		align-items: center;
		gap: 6px;
		padding: 8px;
	}
	.sp {
		flex: 1;
	}
	.z {
		min-width: 36px;
		min-height: 36px;
		padding: 0 8px;
		border-radius: var(--r-md);
		background: var(--chip);
		font-weight: 700;
	}
	.z:disabled {
		opacity: 0.4;
	}
	.rail {
		width: 44px;
		height: 44px;
		margin: 8px 0 0;
		display: grid;
		place-items: center;
		border-radius: var(--r-md);
		background: var(--chip);
	}
	.grip {
		cursor: col-resize;
		position: relative;
		touch-action: none;
	}
	.grip::after {
		content: '';
		position: absolute;
		inset: 0 3px;
		border-radius: 2px;
		background: var(--line, rgb(127 127 127 / 0.25));
	}
	.grip:hover::after {
		background: var(--accent);
	}
	.tools {
		display: flex;
		gap: 6px;
		padding: 8px 14px;
		overflow-x: auto;
		flex-wrap: nowrap;
		scrollbar-width: none;
	}
	.wide .tools {
		flex-wrap: wrap;
		overflow: visible;
	}
	.tool {
		flex: none;
		min-height: 36px;
		padding: 0 12px;
		border-radius: var(--r-md);
		background: var(--chip);
		font-weight: 600;
		font-size: 13px;
		white-space: nowrap;
	}
	.tool.primary,
	.tool[aria-pressed='true'] {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.tool.danger {
		color: var(--debit, #d33);
	}
	.body {
		display: grid;
		gap: 12px;
		align-content: start;
		padding: 4px 14px 24px;
	}
	.cat {
		display: flex;
		align-items: center;
		gap: 8px;
		flex-wrap: wrap;
	}
	.chip {
		padding: 4px 10px;
		border-radius: 999px;
		background: var(--chip);
		font-size: 13px;
		font-weight: 600;
	}
	.chip em {
		font-style: normal;
		color: var(--dim-2);
		font-weight: 500;
	}
	.mini,
	.friends {
		min-height: 32px;
		padding: 0 10px;
		display: inline-flex;
		align-items: center;
		border-radius: var(--r-md);
		background: var(--chip);
		font-size: 13px;
		font-weight: 600;
		justify-self: start;
		color: inherit;
		text-decoration: none;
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
		min-height: 36px;
		padding: 0 8px;
		border-radius: var(--r-md);
		border: 1px solid var(--line, rgb(127 127 127 / 0.3));
		background: var(--raised);
		color: inherit;
		font: inherit;
	}
	.facts {
		margin: 0;
		display: grid;
		grid-template-columns: 1fr auto;
		gap: 4px 16px;
		font-size: 13px;
	}
	.facts dt {
		color: var(--dim-2);
	}
	.facts dd {
		margin: 0;
		text-align: right;
	}
	.empty {
		color: var(--dim-2);
		font-size: 13px;
	}
	.warn {
		margin: 0;
		padding-left: 18px;
		font-size: 12px;
		color: var(--dim-2);
	}
	@media (max-width: 520px) {
		.head-fields {
			grid-template-columns: minmax(0, 1fr);
		}
	}
</style>
