<script lang="ts">
	import Icon from '#lib/ui/Icon.svelte';
	// What opens for one transaction: the details, the "Explain" card, or the
	// edit panel (name, category, note). Under the row on narrow screens, in
	// the side panel on wide ones. FEATURES §10.4, §10.7, §10.9.
	import { tick, untrack } from 'svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import AiLine from './AiLine.svelte';
	import CategoryPicker from './CategoryPicker.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';
	import { slide } from 'svelte/transition';
	import BillBoard from '#lib/receipts/BillBoard.svelte';
	import DeliveryLine from '#lib/receipts/DeliveryLine.svelte';
	import { deliveryOf } from '#lib/receipts/delivery.ts';
	import BillPaper from '#lib/receipts/BillPaper.svelte';
	import KindBody from '#lib/receipts/KindBody.svelte';
	import { kindLine, kindOf, needsLink } from '#lib/receipts/kinds.ts';
	import { replay, glide } from '#lib/motion.ts';
	import { personInitials, splitColor } from '#lib/split/maths.ts';
	import { shareModel } from '#lib/split/share.ts';
	import ShareSheet from '#lib/split/ShareSheet.svelte';
	import RefundSect from './RefundSect.svelte';
	import AvatarFan from '#lib/ui/AvatarFan.svelte';
	import BillItemsEdit from '#lib/receipts/BillItemsEdit.svelte';
	import * as S from '#lib/split/state.ts';
	const whoHad = S.whoHad;

	let { t, side = false }: { t: any; side?: boolean } = $props();

	const name = $derived(M.transactionDisplayName(t, store.merchantNames));
	const account = $derived(M.accountChipText(t, store.cardOverviews, store.accountNames));
	const network = $derived(M.cardNetwork(t, store.cardOverviews));
	const isLeg = $derived(!!(t.transferId || t.transferSelf));
	const note = $derived(store.txnNotes[t.id] || '');
	const remark = $derived(M.transactionNote(t));
	const editing = $derived(store.editId === t.id);
	const info = $derived(store.infoId === t.id);
	const explain = $derived(
		M.txnExplain(t, { accountTag: account, userNote: note }).rows.map((r: any) =>
			r.k === 'Status'
				? { k: 'Status', v: t.tracked ? 'Reviewed' : 'Not reviewed yet' }
				: // The widget points at its pencil key; here the Edit tab writes it (QA R1-16).
					r.k === 'Note' && /✎/.test(r.v)
					? { k: 'Note', v: 'none  ·  add one under Edit' }
					: r
		)
	);

	// The edit fields start from the saved values each time the panel opens.
	let nameText = $state(untrack(() => store.merchantNames[t.groupKey] || ''));
	let noteText = $state(untrack(() => store.txnNotes[t.id] || M.transactionNote(t) || ''));
	let picking = $state(false);
	let onlyThis = $state(false);

	// Group payment (txdb splits): who had what; the splitter is its own page (/split/<id>).
	const split = $derived<any>(t.split ?? null);
	const splitOrder = $derived<string[]>(['You', ...((split?.detail?.people as string[]) ?? (split?.people ?? []).map((p: any) => p.person))]);
	// The bill shows first; the split's settle list sits under it.
	let sharing = $state(false);
	let focusP = $state<string | null>(null);
	// The avatar fan: everyone on the split or picked on the bill, "You" first.
	let active = $state<string | null>(null);
	const fanPeople = $derived.by(() => {
		const names: string[] = [];
		const add = (n: string) => n && n !== 'You' && !names.some((x) => x.toLowerCase() === n.toLowerCase()) && names.push(n);
		for (const p of split?.people ?? []) add(p.person);
		for (const a of Object.values(receipt?.assign ?? {}) as any[]) for (const n of a.people ?? []) add(n);
		if (names.length === 0) return [];
		const exact = !!split?.detail && !split.detail.derived;
		const lines = (receipt?.items ?? []).filter((it: any) => Number(it.amount) > 0);
		const had = (it: any, who: string) => {
			if (exact) return (whoHad(split.detail, it.line) ?? []).includes(who);
			const a = receipt?.assign?.[it.line];
			return who === 'You' ? a?.me !== false : (a?.people ?? []).includes(who);
		};
		// I am out of the split (no share, no item): not in the list at all.
		const out = !!split && Number(split.myShare) === 0 && lines.every((it: any) => !had(it, 'You'));
		return (out ? names : ['You', ...names]).map((n) => {
			const sp = (split?.people ?? []).find((p: any) => p.person === n);
			const mine = lines.filter((it: any) => had(it, n));
			return { name: n, share: n === 'You' ? (split ? split.myShare : null) : (sp?.share ?? null), settled: !!sp?.settled, items: mine.length, names: mine.map((it: any) => String(it.description || it.name || 'Item')) };
		});
	});
	function markPaid(who: string, settled: boolean) {
		store.markPaid(t, who, settled);
	}
	const rs = (n: number) => '₹' + M.formatGrouped(Math.round((Number(n) || 0) * 100) / 100);

	// Bill (receipt) on this payment: open it, link one, or type the lines.
	const receipt = $derived(store.receiptByTxn[t.id] ?? null);
	/** The other photos of this payment: a UPI screen, a petrol dashboard. */
	const others = $derived<any[]>((store.receiptsByTxn[t.id] ?? []).filter((r: any) => r.id !== receipt?.id));
	const delivery = $derived(deliveryOf(store.deliveries, { txnId: t.id }));
	const sm = $derived(split ? shareModel(M.transactionDisplayName(t, store.merchantNames), M.formatFullDate(t.date), split, receipt) : null);
	// Bills are edited only in the view-bill page (/receipts). The row can link, unlink or add a photo.
	let billMode = $state<'' | 'link'>('');
	const dayDiff = (a: string, b: string) => Math.abs((new Date(a).getTime() - new Date(b).getTime()) / 86_400_000);
	const nearby = $derived(
		store.receipts
			.filter((r: any) => needsLink(r) && !kindOf(r).income)
			.map((r: any) => ({ r, d: r.date ? dayDiff(r.date, t.date) : 99, diff: Math.abs(Math.abs(Number(r.total) || 0) - Math.abs(t.amount)) }))
			.sort((a: any, b: any) => a.diff - b.diff || a.d - b.d)
			.slice(0, 6)
	);
	// Unlink asks for a second tap within 4 s (QA R2-5).
	let unlinkArmed = $state(false);
	// Phone layout: the essentials first; the bill opens on a tap, and the bank
	// remark, trip, refund, raw text, explain and unlink wait under "More".
	// The side panel (wide screens) has room for everything.
	let more = $state(false);
	const showMore = $derived(side || more);
	let unlinkTimer: ReturnType<typeof setTimeout> | undefined;
	function unlink(id: string) {
		clearTimeout(unlinkTimer);
		if (!unlinkArmed) {
			unlinkArmed = true;
			unlinkTimer = setTimeout(() => (unlinkArmed = false), 4000);
			return;
		}
		unlinkArmed = false;
		store.unlinkReceipt(id);
	}
	// The note is edited in the Edit panel (with the name and category), not here.

	let nameEl = $state<HTMLInputElement>();
	let thrown = false; // Cancel or Esc: what was typed goes away
	/** Saves what was typed, for the payment the form was opened for. */
	function saveTyped(own: { id: string; group: string; name: string; note: string }): boolean {
		const [nm, nt] = [nameText.trim(), noteText.trim()];
		const [newName, newNote] = [!!own.group && nm !== own.name.trim(), nt !== own.note.trim()];
		if (newName) store.rename(own.group, nm);
		if (newNote) store.setNote(own.id, nt);
		return newName || newNote;
	}
	const typedFor = () => ({ id: t.id, group: t.groupKey ?? '', name: store.merchantNames[t.groupKey] || '', note: store.txnNotes[t.id] || M.transactionNote(t) || '' });
	let form: ReturnType<typeof typedFor> | null = null;
	// Another row, the next one of a review, or the panel closing: nothing typed is lost.
	$effect(() => {
		if (!editing) return;
		untrack(() => {
			thrown = false;
			form = typedFor();
			nameText = form.name;
			noteText = form.note;
		});
		// Set by hand once the panel is drawn: until then the row has the keys.
		void tick().then(() => nameEl?.focus());
		return () => {
			const own = form;
			form = null;
			if (own && !thrown && saveTyped(own)) store.toast('Saved what you typed.', 'credit', undefined, 'edit');
		};
	});
	function saveEdit() {
		if (form) saveTyped(form);
		form = null;
		store.editId = null;
	}
	function cancelEdit() {
		thrown = true;
		store.editId = null;
	}
	// TR10: names you used before, as you type. TR16: a name that already
	// belongs to another payee offers to merge the two.
	const knownNames = $derived([...new Set(Object.values(store.merchantNames))].sort((a, b) => a.localeCompare(b)));
	const listId = `names-${Math.random().toString(36).slice(2, 8)}`;
	const sameName = $derived.by(() => {
		const n = nameText.trim().toLowerCase();
		if (!n || !t.groupKey) return null;
		const hit = Object.entries(store.merchantNames).find(([k, v]) => k !== t.groupKey && String(v).toLowerCase() === n);
		return hit ? hit[0] : null;
	});
	const otherCategory = $derived.by(() => {
		if (!sameName) return null;
		const r = store.transactions.find((x: any) => x.groupKey === sameName && x.category);
		return r ? { category: r.category, sub: r.subcategory } : null;
	});
	function merge() {
		if (!sameName) return;
		store.mergePayee(t.groupKey, sameName);
		if (form) form.name = nameText; // the merge gives the name
		store.editId = null;
	}

	// TR9: a row that looks like a copy of another.
	const twin = $derived(t.dupeOf ? store.transactions.find((x: any) => x.id === t.dupeOf) : null);
	function removeCopy() {
		if (confirm('Remove this row? It looks like a copy of another row saved by a re-fetch. The other row stays.')) store.removeCopy(t.id);
	}

	// RC2: drop a photo of the bill on the row.
	let dropping = $state(false);
	function onDrop(e: DragEvent) {
		e.preventDefault();
		dropping = false;
		const file = [...(e.dataTransfer?.files ?? [])].find((f) => /^image\/(jpeg|png|webp)$/.test(f.type));
		if (!file) {
			store.toast('Drop a JPEG, PNG or WebP photo of the bill.', 'debit');
			return;
		}
		store.uploadReceipt(file, t.id);
	}
	function onPick(e: Event) {
		const file = (e.currentTarget as HTMLInputElement).files?.[0];
		if (file) store.uploadReceipt(file, t.id);
	}

	function pick(cat: string, sub: string) {
		store.setCategory(t, cat, sub, onlyThis);
		picking = false;
		// Review run: a category answer also checks the row, then the next one opens.
		if (store.reviewRun && store.openId === t.id) store.reviewNext(t.id);
	}
	// The bill as a printed receipt in this panel (kept on this device); the table is the default here.
	let panelReceipt = $state(localStorage.getItem('pw.panelbill') === 'receipt');
	const setPanelBill = (on: boolean) => {
		panelReceipt = on;
		localStorage.setItem('pw.panelbill', on ? 'receipt' : 'table');
	};
</script>

<div
	class="panel"
	class:side
	class:dropping
	role="region"
	aria-label="Transaction details"
	ondragover={(e) => {
		if (t.amount < 0 && !isLeg && !receipt && e.dataTransfer?.types.includes('Files')) {
			e.preventDefault();
			dropping = true;
		}
	}}
	ondragleave={() => (dropping = false)}
	ondrop={onDrop}
>
	{#if dropping}<div class="dropzone">Drop the bill photo to link it to this payment</div>{/if}
	{#if side}
		<div class="side-head">
			<CatAvatar category={isLeg ? '' : t.category} sub={t.subcategory} amount={t.amount} transfer={isLeg} size={52} />
			<button class="x" aria-label="Close" onclick={() => store.closeRow()}><Icon name="close" /></button>
		</div>
		<div class="side-title">
			<span class="title">{name}</span>
			<span class="amt" class:debit={t.amount < 0} class:credit={t.amount > 0}>{M.formatAmount(t)}</span>
			<span class="when">{M.formatFullDate(t.date)} · <BankMark bank={t.bank} size={14} />{#if network}<NetworkMark {network} size={14} />{/if} {account}</span>
		</div>
		<div class="tabs" use:glide={{ active: '.tab.on', bg: 'var(--fill-selected)', radius: 'var(--radius)' }}>
			<button class="tab" class:on={!editing && !info} aria-pressed={!editing && !info} onclick={() => { store.editId = null; store.infoId = null; }}>Details</button>
			<button class="tab" class:on={info} aria-pressed={info} onclick={() => store.explain(t.id)}>Explain</button>
		</div>
	{/if}

	{#if editing}
		<div class="edit" role="group" aria-label="Edit {name}">
			<label class="field">
				<span class="label">Name</span>
				<input
					bind:this={nameEl}
					bind:value={nameText}
					list={listId}
					placeholder={t.counterparty || t.merchant}
					autocomplete="off"
					onkeydown={(e) => {
						if (e.key === 'Enter') saveEdit();
						if (e.key === 'Escape') cancelEdit();
					}}
				/>
				<datalist id={listId}>{#each knownNames as n (n)}<option value={n}></option>{/each}</datalist>
				<span class="cap dim3">Applies to every payment from this payee on {t.bank}.</span>
			</label>
			{#if sameName}
				<div class="offer cap">
					<span>“{nameText.trim()}” is already the name of another payee{otherCategory ? ` (${otherCategory.category})` : ''}. Treat them as one payee?</span>
					<button class="btn small" onclick={merge}>Merge payees</button>
				</div>
			{/if}
			{#if !isLeg}
				<div class="field">
					<span class="label">Category</span>
					<div class="cat-line">
						<button class="chipish" aria-expanded={picking} onclick={() => (picking = !picking)}>
							{t.category ? `${t.category}${t.subcategory ? ' › ' + t.subcategory : ''}` : 'Choose category'}
						</button>
						<button class="chipish" aria-pressed={!onlyThis} title="Turn this off to change only this transaction" onclick={() => (onlyThis = !onlyThis)}>
							<span class="box" class:on={!onlyThis} aria-hidden="true"></span>
							All from this payee
						</button>
					</div>
					{#if picking}<CategoryPicker amount={t.amount} current={t.category} onpick={pick} />{/if}
				</div>
			{/if}
			<label class="field">
				<span class="label">Note</span>
				<textarea
					bind:value={noteText}
					rows="3"
					maxlength="500"
					onkeydown={(e) => {
						if (e.key === 'Enter' && (e.ctrlKey || e.metaKey)) saveEdit();
						if (e.key === 'Escape') cancelEdit();
					}}
				></textarea>
			</label>
			{#if receipt && (kindOf(receipt).paper || (receipt.items ?? []).length)}
				<div class="field">
					<span class="label">{kindOf(receipt).label}</span>
					<BillItemsEdit {receipt} />
					<BillBoard {receipt} txn={t} bind:active startUnlocked />
					{#if split}<a class="link cap" href="/split/{t.id}">Exact amounts, percent and shares</a>{/if}
				</div>
			{/if}
			<div class="buttons">
				<button class="btn primary" onclick={saveEdit}>Save</button>
				<button class="btn" onclick={cancelEdit}>Cancel</button>
			</div>
		</div>
	{:else if info}
		<div class="info">
			<dl>
				{#each explain as r (r.k)}
					<dt class="dim2">{r.k}</dt>
					<dd>{r.v}</dd>
				{/each}
			</dl>
			{#if !side}<button class="link cap" onclick={() => (store.infoId = null)}>Close</button>{/if}
		</div>
	{:else}
		<div class="details cap">
			{#if twin}
				<div class="offer warn">
					<span>This looks like a copy of the row from {M.formatDate(twin.date)} with the same amount and bank text. A re-fetch may have saved one payment twice.</span>
					<span class="acts">
						<button class="btn small" onclick={removeCopy}>Remove this copy</button>
						<button class="btn small ghost" onclick={() => store.notDuplicate(t.id, twin.id)}>Not a duplicate</button>
					</span>
				</div>
			{/if}
			{#if t.groupKeyOrig}
				<p class="dim2">Merged with another payee. <button class="link" onclick={() => store.unmergePayee(t.groupKeyOrig)}>Undo merge</button></p>
			{/if}
			{#if receipt}
				<div class="sect bill-first">
					{#if !(receipt.items ?? []).length && kindOf(receipt).id !== 'bill'}
						<KindBody {receipt} txn={t} />
						<button class="link cap" onclick={() => store.openViewer(receipt.id)}>Open with the photo</button>
					{:else if panelReceipt && (receipt.items ?? []).length}
						<BillPaper {receipt} txn={t} ontoggle={() => setPanelBill(false)} toggleLabel="Show the table: split and categories" />
					{:else}
					{#if (receipt.items ?? []).length}<button class="link cap" onclick={() => setPanelBill(true)}>Receipt view</button>{/if}
					<BillBoard {receipt} txn={t} readonly bind:active onmark={markPaid} onexpand={() => store.openViewer(receipt.id)}>
						{#snippet aside()}{#if fanPeople.length > 0 && !isLeg}<AvatarFan people={fanPeople} bind:active />{/if}{/snippet}
					</BillBoard>
					{/if}
				</div>
			{/if}
			{#each others as o (o.id)}
				<button type="button" class="other" onclick={() => store.openViewer(o.id)}><Icon name={kindOf(o).icon} size={16} /><span><b>{kindOf(o).label}</b>{#if kindLine(o)} <span class="dim2">{kindLine(o)}</span>{/if}</span><Icon name="right" size={14} /></button>
			{/each}
			{#if delivery && delivery.state !== 'not_online'}<DeliveryLine d={delivery} />{/if}
			{#if t.ai && !isLeg}<AiLine {t} />
			{:else if !isLeg && !split && t.refundOf === undefined && store.snap?.ai?.ready}
				<p class="ask-line">
					{#if t.aiReason}<span class="dim1">AI: {t.aiReason}</span>{/if}
					<button class="link" disabled={!!store.aiAsking[t.id]} title="The local AI suggests a category. Nothing changes until you approve it." onclick={() => void store.askAi([t.id])}>{store.aiAsking[t.id] ? 'Asking the AI…' : t.aiReason ? 'Ask again' : 'Ask AI for a category'}</button>
				</p>
			{:else if t.aiReason && !isLeg}<p class="ask-line"><span class="dim1">AI: {t.aiReason}</span></p>{/if}
			{#if note || (remark && showMore)}
				<div class="sect note-sect">
					<div class="sect-head"><span class="lbl">{note ? 'Note' : 'Bank remark'}</span></div>
					<p class="note-text">{note || remark}</p>
				</div>
			{/if}

			{#if split && t.amount < 0 && !isLeg}
				<div class="sect split-sect">
					{#if split}
						<div class="sect-head">
							<span class="lbl">{receipt ? 'Paying back' : 'Split · ' + (split.people.length + 1)}</span>
							<span class="acts"><button class="link" onclick={() => (sharing = true)}>Share</button><a class="link" href="/split/{t.id}">Edit split</a></span>
						</div>
						<p class="split-line">mine <b class="num">{rs(split.myShare)}</b> of {rs(split.paid)}{#if split.owed > 0.005} · <span class="owed">{rs(split.owed)} owed</span>{:else} · all paid back ✓{/if}</p>
					{/if}
				</div>
			{/if}

			{#if sharing && sm}<ShareSheet m={sm} person={focusP ?? ''} onclose={() => (sharing = false)} />{/if}
			{#if !receipt && t.amount < 0 && !isLeg}
				<div class="sect">
					{#if billMode === 'link'}
						{#if nearby.length === 0}
							<p class="dim3">No receipt is waiting to be linked. <a class="link" href="/receipts">Add one</a>.</p>
						{/if}
						<ul class="pick">
							{#each nearby as c (c.r.id)}
								<li>
									<button class:exact={c.diff < 0.5} onclick={() => { store.linkReceipt(c.r.id, t.id); billMode = ''; }}>
										{#if c.r.thumbPath || c.r.storedPath}<img src={store.photoUrl(c.r.id)} alt="" loading="lazy" />{/if}
										<span class="mi"><b>{c.r.merchant || 'Receipt'}</b><span class="dim3">{c.r.date ? M.formatDate(c.r.date) : 'No date'}{c.diff < 0.5 ? ' · same amount' : ''}</span></span>
										<span class="num">₹{M.formatGrouped(Math.abs(Number(c.r.total) || 0))}</span>
									</button>
								</li>
							{/each}
						</ul>
						<button class="link" onclick={() => (billMode = '')}>Cancel</button>
					{:else}
						<p class="acts-line">
							<span class="dim3">No bill linked.</span>
							{#if !split}<a class="split-ic inline" href="/split/{t.id}" title="Split with friends (import from Cashew inside)" aria-label="Split with friends"><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="9" cy="8" r="3" /><circle cx="17" cy="9" r="2.5" /><path d="M3.5 19c.6-3 2.8-5 5.5-5s4.9 2 5.5 5M15 14.2c2.6-.3 4.8 1.4 5.5 4.8" /></svg></a>{/if}
							<button class="link" onclick={() => (billMode = 'link')}>Link a receipt</button>
							<label class="link">Add photo<input type="file" accept="image/*" hidden onchange={onPick} /></label>
						</p>
					{/if}
				</div>
			{/if}

			{#if !side}
				<button class="more-btn" aria-expanded={more} onclick={() => (more = !more)}>
					{more ? 'Less' : 'More · trip, refund, bank details'}
					<span class="chev" class:up={more} aria-hidden="true">›</span>
				</button>
			{/if}
			{#if showMore}
			<div class="more-body" transition:slide={{ duration: side ? 0 : 220 }}>
			{#if t.amount < 0 && !isLeg && store.trips.length}
				<div class="sect trip-sect">
					<label class="trip-pick">
						<span class="lbl">Trip</span>
						<select value={t.tripId ?? ''} onchange={(e) => {
							const v = e.currentTarget.value;
							if (v) store.addToTrip(v, t.id);
							else if (t.tripId != null) store.removeFromTrip(t.tripId, t.id);
						}} aria-label="Trip for this payment">
							<option value="">None</option>
							{#each store.trips as tr (tr.id)}<option value={tr.id}>✈ {tr.name}</option>{/each}
						</select>
						{#if t.tripId != null}<a class="link" href="/trips/{t.tripId}">Open trip</a>{/if}
					</label>
				</div>
			{/if}
			{#if receipt}
				<p class="actions-line bill-acts">
					{#if !split}<a class="link" href="/split/{t.id}">Split by amount</a>{/if}
					<span class="spacer"></span>
					<button class="link unlink" class:armed={unlinkArmed} onclick={() => unlink(receipt.id)}>{unlinkArmed ? 'Tap again to unlink the bill' : 'Unlink the bill'}</button>
				</p>
			{/if}
			<RefundSect {t} />
			{#if t.amount < 0 && !isLeg && delivery?.state !== 'waiting' && delivery?.state !== 'received'}<p class="actions-line"><button class="link" onclick={() => void store.setDelivery({ txnId: t.id }, 'wait')}>Wait for delivery</button></p>{/if}

			<div class="sect">
				<div class="sect-head"><span class="lbl">Details</span></div>
				<p><span class="dim2">Raw:</span> {t.merchant}</p>
				<p class="dim1">{M.formatFullDate(t.date)} · {account}</p>
				{#if t.recurring}<p><span class="dim2">Recurring:</span> {t.recurring.title} · paid <span class="rec-ok">✓</span></p>{/if}
				{#if t.balance != null}
					<p>
						<span class="dim2">Balance after this transaction:</span> ₹{M.formatGrouped(t.balance)}{#if t.balanceDerived}<span class="dim3">{' · '}worked out, not read from the statement</span>{/if}
					</p>
				{/if}
			</div>

			{#if side}
				<dl class="more">
					{#each explain.filter((r: any) => ['Counterparty', 'Reference'].includes(r.k) && r.v && r.v !== t.merchant) as r (r.k)}
						<dt class="dim2">{r.k}</dt>
						<dd>{r.v}</dd>
					{/each}
				</dl>
			{/if}
			{#if !side}
				<p class="actions-line">
					<span class="spacer"></span>
					<button class="link" onclick={() => store.explain(t.id)}>Explain</button>
				</p>
			{/if}
			</div>
			{/if}
		</div>
	{/if}
</div>

<style>
	.ask-line { margin: 0; display: flex; flex-wrap: wrap; align-items: baseline; gap: 4px 12px; }
	.note-text {
		margin: 2px 0 8px;
		padding: 10px 12px;
		border-radius: var(--r-md);
		background: color-mix(in srgb, var(--mark-note, var(--accent)) 12%, var(--raised));
		border-left: 3px solid var(--mark-note, var(--accent));
		color: var(--fg);
		font-size: 14px;
		line-height: 1.45;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.more-btn {
		display: flex; align-items: baseline; gap: 10px; width: 100%;
		background: var(--raised); border: 0; border-radius: var(--r-md);
		padding: 10px 12px; color: inherit; font: inherit; text-align: left; cursor: pointer;
	}
	.more-btn { background: none; padding: 8px 0; color: var(--muted); font-size: 0.9em; justify-content: flex-start; }
	.chev { display: inline-block; transform: rotate(90deg); transition: transform 0.2s; opacity: 0.7; }
	.chev.up { transform: rotate(-90deg); }
	@media (prefers-reduced-motion: reduce) { .chev { transition: none; } }
	.acts-line { margin: 0 0 6px; display: flex; flex-wrap: wrap; gap: 4px 12px; align-items: baseline; }
	.panel {
		position: relative;
		min-width: 0;
		max-width: 100%;
		padding: calc(6 * var(--dp)) var(--row-px) calc(10 * var(--dp)) calc(58 * var(--dp));
		animation: open 200ms var(--ease);
	}
	/* Anticipation (a short pull back to the right), then the slide in,
	   then follow through (a 1px overshoot that settles). */
	.panel.side {
		padding: 0;
		display: grid;
		gap: calc(10 * var(--dp));
		animation: side-in var(--t-slow) var(--ease-settle);
	}
	@keyframes side-in {
		0% {
			opacity: 0;
			transform: translateX(8px);
		}
		20% {
			opacity: 0.3;
			transform: translateX(12px);
		}
		75% {
			opacity: 1;
			transform: translateX(-1px);
		}
	}
	.side-head {
		display: flex;
		align-items: flex-start;
		justify-content: space-between;
	}
	.side-title {
		display: grid;
		gap: 2px;
	}
	.title {
		font-size: 18px;
		font-weight: 700;
		overflow-wrap: anywhere;
	}
	.amt {
		font-size: 28px;
		font-weight: 700;
		white-space: nowrap;
	}
	.when {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 6px;
		font-size: 13px;
		color: var(--dim-2);
	}
	.x {
		display: inline-grid;
		place-items: center;
		color: var(--dim-2);
		font-size: var(--fs-title);
		padding: 0 calc(4 * var(--dp));
		border-radius: var(--radius);
	}
	.x:hover {
		background: var(--fill-hover);
	}
	.tabs {
		display: flex;
		gap: calc(4 * var(--dp));
		border-bottom: 1px solid var(--sep);
		padding-bottom: calc(6 * var(--dp));
	}
	.tab {
		height: calc(22 * var(--dp));
		padding: 0 calc(8 * var(--dp));
		border-radius: var(--radius);
		font-size: var(--fs-caption);
		color: var(--dim-2);
	}
	.tab:hover {
		background: var(--fill-hover);
	}
	.tab.on {
		color: var(--fg);
		font-weight: 700;
	}
	.details p {
		margin: calc(3 * var(--dp)) 0;
		overflow-wrap: anywhere;
	}
	.sect {
		display: grid;
		grid-template-columns: minmax(0, 1fr);
		min-width: 0;
		gap: 6px;
		margin: 10px 0 0;
		padding-top: 10px;
		border-top: 1px solid var(--sep);
	}
	.sect-head {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 10px;
	}
	.sect-head .lbl {
		font-size: 12px;
		font-weight: 700;
		color: var(--dim-2);
	}
	.acts {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		justify-content: flex-end;
		gap: 12px;
	}
	.unlink {
		margin-left: 12px;
	}
	.unlink.armed {
		color: var(--debit);
	}
	/* Touch: every text link in the panel is a 44 px target (QA R2-5). */
	@media (pointer: coarse) {
		.link {
			display: inline-flex;
			align-items: center;
			min-height: 44px;
			padding: 0 4px;
		}
		.acts {
			gap: 8px 16px;
		}
		.unlink {
			margin-left: 16px;
		}
	}
	.sect p {
		margin: 0;
	}
	.bill-acts .unlink {
		margin-left: 0;
	}
	.pick button {
		display: flex;
		align-items: flex-start;
		gap: 10px;
		padding: 8px;
		border-radius: var(--r-md);
		background: var(--raised);
		text-decoration: none;
		color: inherit;
		width: 100%;
		text-align: left;
	}
	.pick {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
	}
	.pick button:hover {
		background: var(--fill-selected);
	}
	.pick button.exact {
		background: var(--credit-container);
	}
	.pick img {
		width: 44px;
		height: 44px;
		border-radius: var(--r-sm);
		object-fit: cover;
		flex: none;
	}
	.mi {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 1px;
	}
	.more {
		margin: 10px 0;
		padding-top: 10px;
		border-top: 1px solid var(--sep);
	}
	.actions-line {
		display: flex;
		gap: calc(10 * var(--dp));
		align-items: baseline;
	}
	.spacer {
		flex: 1;
	}
	dl {
		margin: 0;
		display: grid;
		grid-template-columns: auto 1fr;
		gap: calc(3 * var(--dp)) calc(12 * var(--dp));
		font-size: var(--fs-caption);
	}
	dd {
		margin: 0;
		overflow-wrap: anywhere;
	}
	.link {
		color: var(--accent);
		font-weight: 700;
		font-size: var(--fs-caption);
	}
	.edit {
		display: grid;
		gap: calc(10 * var(--dp));
	}
	.field {
		display: grid;
		gap: calc(4 * var(--dp));
	}
	.label {
		font-size: var(--fs-caption);
		font-weight: 700;
		color: var(--dim-2);
	}
	input,
	textarea {
		width: 100%;
		padding: calc(6 * var(--dp)) calc(10 * var(--dp));
		border-radius: calc(8 * var(--dp));
		background: var(--chip);
		border: 1px solid transparent;
		resize: vertical;
	}
	input:focus,
	textarea:focus {
		border-color: var(--accent);
		background: rgb(var(--fg-rgb) / 0.12);
	}
	input::placeholder {
		color: var(--dim-4);
	}
	.cat-line {
		display: flex;
		flex-wrap: wrap;
		gap: calc(5 * var(--dp));
	}
	.chipish {
		height: calc(26 * var(--dp));
		padding: 0 calc(9 * var(--dp));
		border-radius: var(--r-pill);
		background: var(--chip);
		font-size: var(--fs-caption);
	}
	.chipish:hover {
		background: var(--chip-hover);
	}
	.chipish {
		display: inline-flex;
		align-items: center;
		gap: calc(5 * var(--dp));
	}
	.box {
		width: calc(11 * var(--dp));
		height: calc(11 * var(--dp));
		border-radius: calc(3 * var(--dp));
		border: 1px solid var(--dim-2);
		display: inline-grid;
		place-items: center;
	}
	.box.on {
		background: var(--accent);
		border-color: var(--accent);
	}
	.box.on::after {
		content: '';
		width: 40%;
		height: 65%;
		border: solid var(--bg);
		border-width: 0 2px 2px 0;
		transform: translateY(-10%) rotate(45deg);
	}
	.buttons {
		display: flex;
		gap: calc(6 * var(--dp));
	}
	.btn {
		height: calc(26 * var(--dp));
		padding: 0 calc(10 * var(--dp));
		border-radius: var(--radius);
		font-size: var(--fs-caption);
		font-weight: 700;
		background: var(--fill-normal);
		border: 1px solid var(--border-normal);
	}
	.btn:hover {
		background: var(--fill-hover);
	}
	.btn.primary {
		color: var(--accent);
		background: rgb(var(--accent-rgb) / 0.06);
		border-color: rgb(var(--accent-rgb) / 0.4);
	}
	@media (max-width: 639px) {
		.panel:not(.side) {
			padding-left: var(--row-px);
		}
	}
	@keyframes open {
		from {
			opacity: 0;
			transform: translateY(-4px);
		}
	}
	.dropping {
		outline: 2px dashed var(--accent);
		outline-offset: 4px;
		border-radius: var(--r-md);
	}
	.dropzone {
		position: absolute;
		inset: 0;
		z-index: 5;
		display: grid;
		place-items: center;
		border-radius: var(--r-md);
		background: rgb(var(--accent-rgb) / 0.12);
		color: var(--accent-text);
		font-weight: 700;
		pointer-events: none;
	}
	.offer {
		display: grid;
		gap: 8px;
		margin: 4px 0 10px;
		padding: 10px 12px;
		border-radius: var(--r-md);
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.offer.warn {
		background: color-mix(in srgb, var(--pending) 16%, transparent);
		color: var(--fg);
	}
	.offer .acts {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.offer .btn {
		justify-self: start;
	}
	.split-line { margin: 2px 0 6px; }
	.owed { color: var(--debit); }
	.split-ic { display: inline-grid; place-items: center; align-self: center; width: 28px; height: 28px; margin: -4px 0; border-radius: var(--r-md); color: var(--dim-1); transition: background 120ms, color 120ms; touch-action: manipulation; }
	.split-ic:hover { background: var(--fill-hover); color: var(--accent-text); }
	.split-ic svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; }
	.split-ic.inline { order: 9; margin: 0 0 0 auto; }
	.rec-ok { color: var(--credit); }
	.trip-pick { display: flex; align-items: center; gap: 10px; }
	.trip-pick select { height: 34px; padding: 0 10px; border: 0; border-radius: var(--r-md); background: var(--chip); color: var(--fg); font: inherit; font-size: 13px; }
	.other { width: 100%; display: flex; align-items: center; gap: 9px; min-height: 44px; padding: 0 12px; border-radius: var(--r-md); background: var(--chip); font-size: 13.5px; text-align: left; }
	.other > span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.other:hover { background: var(--chip-hover); }
</style>
