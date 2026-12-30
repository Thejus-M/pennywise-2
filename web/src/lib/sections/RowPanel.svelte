<script lang="ts">
	import ShareSheet from '#lib/split/ShareSheet.svelte';
	import { shareModel } from '#lib/split/share.ts';
	// One open payment: beside the list on a PC, under its row on a phone. There is no edit mode: the name,
	// the note and the category change where they stand, save at once and have Undo.
	import { isPdf } from '#lib/pdf.ts';
	import { goto } from '$app/navigation';
	import { tick, untrack } from 'svelte';
	import { slide } from 'svelte/transition';
	import { quintOut, reduced } from '#lib/motion.ts';
	import { store, M } from '#lib/store.svelte.ts';
	import Button from '#lib/ui/Button.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import InlineEdit from '#lib/ui/InlineEdit.svelte';
	import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
	import CatIcon from '#lib/ui/CatIcon.svelte';
	import TxnMark from '#lib/ui/TxnMark.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import AccountMark from '#lib/ui/AccountMark.svelte';
	import AvatarFan from '#lib/ui/AvatarFan.svelte';
	import BillBoard from '#lib/receipts/BillBoard.svelte';
	import BillPaper from '#lib/receipts/BillPaper.svelte';
	import KindBody from '#lib/receipts/KindBody.svelte';
	import DeliveryLine from '#lib/receipts/DeliveryLine.svelte';
	import { deliveryOf } from '#lib/receipts/delivery.ts';
	import { kindLine, kindOf, needsLink } from '#lib/receipts/kinds.ts';
	import { whoHad } from '#lib/split/state.ts';
	import AiLine from './AiLine.svelte';
	import BankFacts from './BankFacts.svelte';
	import CategoryChoice from './CategoryChoice.svelte';
	import CategoryPicker from './CategoryPicker.svelte';
	import ReadStatus from '#lib/receipts/ReadStatus.svelte';
	import RefundSect from './RefundSect.svelte';
	import CardChoice from './CardChoice.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import FuelBack from '#lib/vehicles/FuelBack.svelte';
	import VehicleTag from '#lib/vehicles/VehicleTag.svelte';
	import UpiCard from '#lib/receipts/kinds/UpiCard.svelte';
	import FuelCard from '#lib/vehicles/FuelCard.svelte';
	import { fuelPhotos, isPetrol } from '#lib/vehicles/vehicles.ts';
	import WhyNoRule from '#lib/rules/WhyNoRule.svelte';
	import RecurringForm from '#lib/recurring/RecurringForm.svelte';
	import SplitLines from './SplitLines.svelte';

	// The page draws a new panel for each payment ({#key id}): `own` is the one this panel is about, also
	// while it leaves and `t` is already the next one.
	let { t, side = false }: { t: any; side?: boolean } = $props();
	const own = untrack(() => t);

	const name = $derived(M.transactionDisplayName(t, store.merchantNames));
	const account = $derived(M.accountChipText(t, store.cardOverviews, store.accountNames));
	const network = $derived(M.cardNetwork(t, store.cardOverviews));
	const isLeg = $derived(!!(t.transferId || t.transferSelf));
	const out = $derived(t.amount < 0);
	const note = $derived(store.txnNotes[t.id] || '');
	const remark = $derived(M.transactionNote(t));
	/** The remark typed when it was paid is the note until the user writes one. */
	const noteShown = $derived(store.noteOf(t));
	function saveNote(v: string | number | null) {
		const n = String(v ?? '');
		// Cleared, with no note of the user: the remark stays, and there is nothing to save.
		if (!n.trim() && !store.txnNotes[own.id]) return;
		return store.setNote(own.id, n);
	}
	const hasPayee = $derived(!!t.groupKey?.startsWith('payee:'));
	const many = $derived(store.countOf(t.groupKey ?? ''));
	const reviewing = $derived(store.reviewRun && store.openId === t.id && !isLeg);

	// ---- name, note, category ---------------------------------------------
	let nameEd = $state<InlineEdit>();
	let noteEd = $state<InlineEdit>();
	let catEd = $state<CategoryChoice>();
	let onlyThis = $state(untrack(() => store.people.some((p: any) => p.name.toLowerCase() === M.transactionDisplayName(t, store.merchantNames).toLowerCase())));
	$effect(() => {
		const w = store.want;
		if (w?.id !== own.id) return;
		untrack(() => {
			if ((w!.what === 'name' && !side) || (w!.what === 'category' && !reviewing)) more = true; // the field is under "More"
			// Set by hand once the panel is drawn: until then the row has the keys.
			void tick().then(() => {
				if (store.want === w) store.want = null;
				if (w!.what === 'name') void nameEd?.start();
				else if (w!.what === 'note') void writeNote();
				else catEd?.start(); // in a review run the picker is here already
			});
		});
	});
	/** The name each payee goes by, with its key: to offer them, and to see that a name is taken. */
	const payees = $derived(new Map<string, string>(store.transactions.filter((x: any) => x.groupKey?.startsWith('payee:') && x.groupKey !== t.groupKey).map((x: any) => [M.transactionDisplayName(x, store.merchantNames).toLowerCase(), x.groupKey])));
	const names = $derived([...new Set<string>([...payees.values()].map((k) => k.slice(6)))].sort((a, b) => a.localeCompare(b)));
	const taken = (v: string) => payees.has(v.toLowerCase()) && v.toLowerCase() !== name.toLowerCase();
	function merge(v: string, close: () => void) {
		const to = payees.get(v.toLowerCase());
		close();
		// The payee of now: a new name given in this panel changed it.
		const from = store.transactions.find((x: any) => x.id === own.id)?.groupKey ?? own.groupKey;
		if (to) void store.mergePayee(from, to);
	}
	/** Esc in the panel goes back to its row. */
	function key(e: KeyboardEvent) {
		if (e.key !== 'Escape' || e.defaultPrevented) return;
		const row = document.querySelector<HTMLElement>(`[data-row][data-id="${CSS.escape(own.id)}"]`);
		if (!row || row.contains(e.target as Node)) return;
		e.preventDefault();
		e.stopPropagation();
		row.focus();
	}
	const pick = (cat: string, sub: string) => void store.reviewPick(t, cat, sub, onlyThis);

	// ---- the bill ----------------------------------------------------------
	const receipt = $derived(store.receiptByTxn[t.id] ?? null);
	// The UPI slip shows its remark already: a note that says the same is not shown twice.
	const squash = (x: unknown) => String(x ?? '').toLowerCase().replace(/[^\p{L}\p{N}]+/gu, '');
	const sameAsSlip = $derived.by(() => {
		const n = squash(noteShown);
		return !!n && (store.receiptsByTxn[t.id] ?? []).some((r: any) => r.kind === 'upi' && !r.scanning && squash(r.upi?.remark) === n);
	});
	/** A payment shows its note and its bill; all that can be changed waits under "More". */
	const folds = $derived(!isLeg);
	let more = $state(false);
	const glyph = $derived(t.category ? M.subcategoryIcon(t.category, t.subcategory, store.categories) || M.categoryIcon(t.category, store.categories) : '');
	$effect(() => {
		if (store.infoId === own.id) more = true;
	});
	function toggleMore() {
		more = !more;
		if (!more && store.infoId === own.id) store.infoId = null;
	}
	/** The other photos of this payment: a UPI screen, a petrol dashboard. */
	/** A petrol payment: one card tells its slip, its dashboard and its vehicle. */
	const fuel = $derived(out && !isLeg ? fuelPhotos(t, store.receiptsByTxn[t.id] ?? []) : null);
	const inCard = $derived((r: any) => !!r && (r.id === fuel?.slip?.id || r.id === fuel?.dash?.id));
	const others = $derived<any[]>((store.receiptsByTxn[t.id] ?? []).filter((r: any) => r.id !== receipt?.id && !inCard(r)));
	const items = $derived((receipt?.items ?? []).length);
	const split = $derived<any>(t.split ?? null);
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
		// Everybody, me too, also with a share of nothing.
		return ['You', ...names].map((n) => {
			const sp = (split?.people ?? []).find((p: any) => p.person === n);
			const mine = lines.filter((it: any) => had(it, n));
			return { name: n, share: n === 'You' ? (split ? split.myShare : null) : (sp?.share ?? null), settled: !!sp?.settled, items: mine.length, names: mine.map((it: any) => String(it.description || it.name || 'Item')) };
		});
	});
	// The bill as a printed receipt in this panel (kept on this device); the table is the default here.
	let paper = $state(localStorage.getItem('pw.panelbill') === 'receipt');
	/** A ticket looks like a ticket; the table is one tap away in its menu. */
	let table = $state(false);
	const ticket = $derived(!!receipt && kindOf(receipt).id !== 'bill' && (!items || !table));
	function setPaper(on: boolean) {
		paper = on;
		localStorage.setItem('pw.panelbill', on ? 'receipt' : 'table');
	}
	const billMenu = $derived<MenuItem[]>([
		...(items && receipt && kindOf(receipt).id !== 'bill' ? [{ icon: 'receipt' as const, label: table ? 'Show as a ticket' : 'Show as a table', run: () => (table = !table) }] : []),
		...(items && kindOf(receipt).id === 'bill' ? [{ icon: 'receipt' as const, label: paper ? 'Show as a table' : 'Show as a receipt', run: () => setPaper(!paper) }] : []),
		{ icon: 'unlink' as const, label: 'Unlink the bill', run: () => void store.unlinkReceipt(receipt.id) }
	]);

	let repeating = $state(false);
	let refunding = $state(false);
	/** Money back, other than the card's petrol return (that one has its own line). */
	const refunds = $derived((t.refundedAmount ?? 0) > (t.fuelBack ?? 0) + 0.001);
	let tripping = $state(false);
	let onVehicle = $state(false);
	/** The empty note was asked for: its field is there until it is left. */
	let noting = $state(false);
	async function writeNote() {
		noting = true;
		await tick();
		await noteEd?.start();
	}
	/** What is needed now and then: one ⋯ menu, so that an open payment stays calm. */
	const rare = $derived.by<MenuItem[]>(() => {
		const off = store.offline;
		const list: MenuItem[] = [];
		if (!noteShown && !folds) list.push({ icon: 'note', label: 'Add a note', disabled: off, run: () => void writeNote() });
		const past: MenuItem = { icon: 'clock', label: 'Change history', disabled: off, run: () => void goto(`/activity?txn=${encodeURIComponent(t.id)}`) };
		if (near) list.push({ icon: 'copy', label: 'Saved twice: hide this one', disabled: off, run: () => (pairing = true) });
		if (isLeg) return [...list, past];
		if (out && !t.vehicleId && store.vehicles.length && !isPetrol(t, store.receiptsByTxn[t.id] ?? [])) list.push({ icon: 'car', label: 'It was for a vehicle', disabled: off, run: () => (onVehicle = true) });
		if (!split) list.push({ icon: 'swap', label: out ? 'Moved to my own account' : 'Came from my own account', disabled: off, run: () => void store.markOwnTransfer(t.id) });
		if (out && t.accountType !== 'credit') list.push({ icon: 'card', label: 'It paid a card bill', disabled: off, run: () => (paidCard = true) });
		if (out && !receipt) list.push({ icon: 'link', label: 'Link a bill', disabled: off, run: () => (linking = true) });
		if (out && folds && receipt) list.push({ icon: 'unlink', label: 'Unlink the bill', disabled: off, run: () => void store.unlinkReceipt(receipt.id) });
		if (out && store.trips.length && !trip) list.push({ icon: 'plane', label: 'Add to a trip', disabled: off, run: () => (tripping = true) });
		if (hasPayee && !t.recurring) list.push({ icon: 'repeat', label: 'It comes back regularly', disabled: off, run: () => (repeating = true) });
		if (canWait) list.push({ icon: 'truck', label: 'Wait for a delivery', disabled: off, run: waitFor });
		if (!refunds && t.refundOf === undefined && t.refundState !== 'pending') list.push({ icon: 'undo', label: out ? 'Refund' : 'This is a refund', disabled: off, run: () => (refunding = true) });
		if (!split && t.refundOf === undefined && !t.ai && store.snap?.ai?.ready) list.push({ icon: 'sparkle', label: 'Ask the AI for a category', disabled: off || !!store.aiAsking[t.id], run: () => void store.askAi([t.id]) });
		list.push(past);
		return list;
	});
	let linking = $state(false);
	let paidCard = $state(false);
	let allBills = $state(false);
	const days = (a: string, b: string) => Math.abs((new Date(a).getTime() - new Date(b).getTime()) / 86_400_000);
	const waiting = $derived(
		!linking ? [] : store.receipts
			.filter((r: any) => needsLink(r) && !kindOf(r).income)
			.map((r: any) => ({ r, d: r.date ? days(r.date, t.date) : 99, diff: Math.abs(Math.abs(Number(r.total) || 0) - Math.abs(t.amount)) }))
			.sort((a: any, b: any) => a.diff - b.diff || a.d - b.d)
	);
	const fits = $derived(waiting.filter((c: any) => c.diff < 0.5 && c.d <= 7));
	const listed = $derived(allBills ? waiting.slice(0, 12) : fits);
	let fileEl = $state<HTMLInputElement>();
	function onFile(e: Event) {
		const el = e.currentTarget as HTMLInputElement;
		if (el.files?.[0]) void store.uploadReceipt(el.files[0], t.id);
		el.value = '';
	}

	// A photo of the bill dropped on the panel. On money in there is no bill to add.
	const canDrop = $derived(out && !isLeg && !store.offline);
	let dropping = $state(false);
	function over(e: DragEvent) {
		if (!e.dataTransfer?.types.includes('Files')) return;
		e.preventDefault(); // also where it is not allowed: else the browser opens the file and leaves the app
		e.dataTransfer.dropEffect = canDrop ? 'copy' : 'none';
		dropping = canDrop;
	}
	function onDrop(e: DragEvent) {
		e.preventDefault();
		dropping = false;
		if (!canDrop) return;
		const file = [...(e.dataTransfer?.files ?? [])].find((f) => /^image\/(jpeg|png|webp)$/.test(f.type) || isPdf(f));
		if (file) void store.uploadReceipt(file, t.id);
		else store.toast('Drop a JPEG, PNG or WebP photo, or a PDF, of the bill.', 'debit');
	}

	// ---- trip, delivery, copy ----------------------------------------------
	const trip = $derived(t.tripId != null ? store.trips.find((x: any) => x.id === t.tripId) : null);
	/** The trips in whose days this payment is come first. */
	const trips = $derived([...store.trips].sort((a: any, b: any) => Number(inDays(b)) - Number(inDays(a))));
	const inDays = (x: any) => t.date >= x.start && t.date <= x.end;
	const delivery = $derived(deliveryOf(store.deliveries, { txnId: t.id }));
	const canWait = $derived(out && !isLeg && delivery?.state !== 'waiting' && delivery?.state !== 'received');
	const waitFor = () => void store.setDelivery({ txnId: t.id }, 'wait');
	/** Another payment with the same account and amount, a few days away at most: the user can say that it is the same one. */
	const near = $derived(t.dupeOf ? null : (store.transactions
		.filter((x: any) => x.id !== t.id && x.accountId === t.accountId && x.amount === t.amount && days(x.date, t.date) <= 5)
		.sort((a: any, b: any) => days(a.date, t.date) - days(b.date, t.date))[0] ?? null));
	let pairing = $state(false);
	const seen = $derived(t.dupeOf ? store.transactions.find((x: any) => x.id === t.dupeOf) : null);
	const twin = $derived(seen ?? (pairing ? near : null));
	// A bill with no split can be shared too: as text or as a picture.
	let sharingBill = $state(false);
	const billShare = $derived(sharingBill ? shareModel(M.transactionDisplayName(t, store.merchantNames), M.formatFullDate(t.date), split ?? { paid: Math.abs(Number(t.amount)) || 0, myShare: Math.abs(Number(t.amount)) || 0, people: [] }, receipt) : null);
</script>

{#snippet billLine(r: any)}
	{#if r.kind === 'upi' && !r.scanning && r.readState !== 'failed'}<UpiCard receipt={r} txn={t} />{:else}
	<button type="button" class="other" onclick={() => store.openViewer(r.id)}><Icon name={kindOf(r).icon} size={16} /><span><b>{kindOf(r).label}</b>{#if kindLine(r)}{' '}<span class="dim">{kindLine(r)}</span>{:else if r.items?.length}{' '}<span class="dim">{r.items.length} items</span>{/if}</span><Icon name="right" size={14} /></button>{/if}
{/snippet}
{#snippet nameField()}
	<InlineEdit bind:this={nameEd} value={name} label="Name" size={side ? 'text' : 'control'} wide max={80} {names} allowEmpty editable={hasPayee && !store.offline} check={taken}
		hint={many > 1 ? `Changes all ${many} payments from this payee. Empty: the name of the bank.` : 'Empty: the name of the bank.'}
		onheld={(v) => store.toast(`Not renamed: “${v}” is another payee.`, 'debit', undefined, 'edit')}
		onsave={(v) => store.rename(own, String(v ?? ''))}>
		{#snippet stop(v, close)}
			<div class="offer">
				<span>You already have a payee “{v}” with {store.countOf(payees.get(v.toLowerCase()) ?? '')} payments. Make them one?</span>
				<span class="acts"><Button small kind="tonal" onclick={() => merge(v, close)}>Make them one</Button><Button small kind="quiet" onclick={close}>Keep the old name</Button></span>
			</div>
		{/snippet}
	</InlineEdit>
{/snippet}

{#snippet noteField()}
	<InlineEdit bind:this={noteEd} value={noteShown} label="Note" lines={2} size="control" wide allowEmpty max={500} empty="Add a note" editable={!store.offline} hint={remark ? 'Empty: the remark typed when you paid.' : ''} onsave={saveNote} />
{/snippet}
{#snippet facts()}
	<dl class="facts">
		{#if !side && hasPayee}<dt>Name</dt><dd>{@render nameField()}</dd>{/if}
		{#if !isLeg && !reviewing}<dt>Category</dt>
			<dd class="cat"><CategoryChoice bind:this={catEd} {t} />
				{#if store.aiAsking[t.id]}<span class="asking" role="status"><Icon name="sparkle" size={13} />The AI looks at it…</span>{/if}
			</dd>
			{#if t.categoryParts}<dt>From the bill</dt>
				<dd><ul class="cats">{#each t.categoryParts as p (p.category + p.subcategory)}<li><CatAvatar category={p.category} sub={p.subcategory} amount={-1} size={24} badge={false} /><span>{p.category || 'No category'}{#if p.subcategory}{' › '}{p.subcategory}{/if}</span><span class="num">₹{M.formatGrouped(p.amount)}</span></li>{/each}</ul></dd>{/if}{/if}
		{#if !store.cashewTracks && !reviewing}<dt class="sr">Reviewed</dt><dd class="rev"><Button small icon={t.tracked ? 'check' : undefined} pressed={!!t.tracked} disabled={store.offline} title="R" onclick={() => void store.toggleReviewed(t)}>{t.tracked ? 'Reviewed' : 'Mark as reviewed'}</Button></dd>{/if}
	</dl>
	{#if store.offline}<p class="dim small">Changes need the server.</p>{/if}

	{#if t.ai && !isLeg && !reviewing}{#if !folds}<AiLine {t} />{/if}
	{:else if t.aiReason && !isLeg}<p class="aiwhy"><Icon name="sparkle" size={13} /><span><b>Why the AI chose it:</b> {t.aiReason}</span></p>{/if}
{/snippet}
{#snippet state()}
	{#if delivery && delivery.state !== 'not_online'}<DeliveryLine d={delivery} />{/if}
	{#if split && out && !isLeg}<SplitLines {t} {receipt} />{/if}
	{#if trip}<p class="ontrip"><Icon name="plane" size={15} /><a href="/trips/{trip.id}">{trip.name}</a><IconBtn icon="close" label="Take it out of the trip" tip="left" size={15} onclick={() => void store.removeFromTrip(trip.id, t.id)} /></p>{/if}
{/snippet}
<!-- What people do most with a payment. The rest is in the ⋯ menu. -->
{#snippet quick()}
	{#if out && !isLeg}
		<Button small icon="camera" disabled={store.offline} onclick={() => fileEl?.click()}>{receipt ? 'Another photo' : 'Add a photo'}</Button>
		<input bind:this={fileEl} type="file" accept="image/*,application/pdf" hidden onchange={onFile} />
		{#if !split}<Button small icon="users" href="/split/{t.id}">Split</Button>{/if}
		{#if receipt}<Button small icon="up" onclick={() => (sharingBill = true)}>Share</Button>{/if}
	{/if}
{/snippet}
{#snippet doing()}
	{#if paidCard}<CardChoice id={t.id} onclose={() => (paidCard = false)} />{/if}
	{#if linking}
		<section>
			<div class="top"><h3>{allBills ? 'Bills without a payment' : 'Fits'}</h3><Button small kind="quiet" onclick={() => (linking = allBills = false)}>Cancel</Button></div>
			{#if !listed.length}<p class="dim">{waiting.length ? `No waiting bill fits ${M.formatAmount(t).replace(/^[-+]/, '')}.` : 'No bill waits for a payment.'}</p>{/if}
			<ul class="bills">
				{#each listed as c (c.r.id)}
					<li><button type="button" onclick={() => { linking = allBills = false; void store.linkReceipt(c.r.id, t.id); }}>
						{#if c.r.thumbPath || c.r.storedPath}<img src={store.smallPhotoUrl(c.r.id)} alt="" loading="lazy" />{/if}
						<span class="mi"><b>{c.r.merchant || kindOf(c.r).label}</b><span class="dim small">{c.r.date ? M.formatDate(c.r.date) : ''}</span></span>
						<span class="num">₹{M.formatGrouped(Math.abs(Number(c.r.total) || 0))}</span>
					</button></li>
				{/each}
			</ul>
			{#if !allBills && waiting.length > fits.length}<Button small kind="quiet" onclick={() => (allBills = true)}>Show other bills</Button>{/if}
		</section>
	{/if}

	{#if !isLeg}
		{#if refunding || refunds || t.refundMaybe || t.refundOf !== undefined || t.refundState === 'pending'}<RefundSect {t} />{/if}
		<div class="do">
			{@render quick()}
			{#if rare.length}<Menu items={rare} label="More actions" />{/if}
		</div>
	{:else if rare.length}<div class="do"><Menu items={rare} label="More actions" /></div>{/if}
	{#if t.groupKeyOrig}<p class="dim small">Merged with another payee. <Button small kind="quiet" onclick={() => store.unmergePayee(t.groupKeyOrig)}>Undo the merge</Button></p>{/if}
	<BankFacts {t} />
	{#if repeating}<RecurringForm txn={t} onclose={() => (repeating = false)} />{/if}
{/snippet}

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="panel" class:side class:dropping role="region" aria-label="Payment: {name}" ondragover={over} ondragleave={(e) => { if (!e.currentTarget.contains(e.relatedTarget as Node)) dropping = false; }} ondrop={onDrop} onkeydown={key}>
	{#if dropping}<div class="dropzone">{receipt ? 'Drop to add another photo' : 'Drop the photo of the bill here'}</div>{/if}
	{#if side}
		<header>
			<CatAvatar category={isLeg ? '' : t.category} sub={t.subcategory} amount={t.amount} transfer={isLeg} parts={t.categoryParts} size={44} />
			<div class="who">
				<h2>{@render nameField()}</h2>
				<span class="amt num" class:debit={out && !isLeg} class:credit={!out && !isLeg}>{M.formatAmount(t)}</span>
				<span class="when">{M.formatFullDate(t.date)}{' · '}<AccountMark card={t.accountType === 'credit'} bank={t.bank} last4={t.last4} {network} size={12} text={account} />{#if t.status && t.status !== 'settled'}<b class="tag">Pending</b>{/if}</span>
			</div>
			<IconBtn icon="close" label="Close" tip="left" onclick={() => store.closeRow()} />
		</header>
	{/if}

	{#if twin}
		<div class="offer warn">
			<b>Saved twice?</b>
			<span>Two payments have the same account and amount:</span>
			{#each [t, twin] as x (x.id)}<span class="pair">{M.formatFullDate(x.date)} · {M.accountChipText(x, store.cardOverviews, store.accountNames)}{x.id === t.id ? ' (this one)' : ''}</span>{/each}
			<span class="acts">
				<Button small kind="tonal" onclick={() => void store.removeCopy(t.id, seen ? undefined : twin.id)}>Hide this copy</Button>
				<Button kind="quiet" small onclick={() => (seen ? store.notDuplicate(t.id, twin.id) : (pairing = false))}>They are two payments</Button>
			</span>
		</div>
	{/if}

	{#if reviewing}
		{#if t.ai}<AiLine {t} />{:else if t.aiReason}<p class="aiwhy"><Icon name="sparkle" size={13} /><span><b>Why the AI chose it:</b> {t.aiReason}</span></p>{/if}
		<div class="pick"><CategoryPicker amount={t.amount} current={t.category} sub={t.subcategory} txn={t} focus={store.wide ? 'first' : false} scope bind:onlyThis onpick={pick} /></div>
	{/if}

	{#if folds}
		<div class="head">
			<span class="incat" class:none={!t.category}>{#if t.categoryParts}<CatAvatar parts={t.categoryParts} size={26} badge={false} /><span>{t.categoryParts.map((p: any) => p.subcategory || p.category || 'No category').join(', ')}</span>{:else}{#if t.category}<CatIcon {glyph} size={18} />{/if}{#if t.noClue && !t.category && !store.offline}<Button small kind="tonal" title="The AI found no clue. Your pick also files the next payments of this payee." onclick={() => (store.want = { id: t.id, what: 'category' })}>No clue: pick one</Button>{:else}<span>{t.category || ''}{#if t.subcategory}{' › '}{t.subcategory}{/if}</span>{/if}{/if}</span>
			<button type="button" class="morebtn" aria-expanded={more} onclick={toggleMore}>{more ? 'Less' : 'More'}<Icon name={more ? 'up' : 'down'} size={14} /></button>
		</div>
		{#if t.ai && !reviewing}<AiLine {t} />{/if}
		<!-- Only the AI's category, or none: the rules may have missed it. -->
		{#if !store.offline && (!t.category || (t.ai && !t.ai.change)) && !t.split}<WhyNoRule {t} />{/if}
	{/if}

	{#if (noteShown && !sameAsSlip) || noting || more}
		<div class="note" class:empty={!noteShown}><TxnMark kind="note" size={18} /><div>{@render noteField()}</div></div>
	{/if}
	{#if out && !isLeg && !reviewing}{#if fuel}<FuelCard {t} photos={fuel} bind:picking={onVehicle} />{:else}<FuelBack {t} /><VehicleTag {t} bind:picking={onVehicle} />{/if}{/if}
	{#if folds && more}<div class="edit" transition:slide={{ duration: reduced() ? 0 : 240, easing: quintOut }}>{@render facts()}{@render doing()}</div>{/if}
	{#if !folds}{@render facts()}{@render state()}{/if}

	{#if inCard(receipt)}<!-- the petrol card tells it -->
	{:else if receipt && side}
		<section>
			<div class="top"><h3>{kindOf(receipt).label}{#if items}{' · '}{items} {items === 1 ? 'item' : 'items'}{/if}</h3>
				<span class="acts"><Button small kind="quiet" onclick={() => store.openViewer(receipt.id)}>Open</Button><Menu items={billMenu} label="More about the bill" /></span></div>
			{#if ticket}<KindBody {receipt} txn={t} />
			{:else if paper && items}<BillPaper {receipt} txn={t} picks={!store.offline} ontoggle={() => setPaper(false)} toggleLabel="Show the table: split and categories" />
			{:else}
				<BillBoard {receipt} txn={t} readonly bind:active onmark={(who, settled) => store.markPaid(t, who, settled)} onexpand={() => store.openViewer(receipt.id)}>
					{#snippet aside()}{#if fanPeople.length > 0 && !isLeg}<AvatarFan people={fanPeople} bind:active />{/if}{/snippet}
				</BillBoard>
			{/if}
		</section>
	{:else if receipt && !side}
		<section class="paperside" aria-label={kindOf(receipt).label}>
			{#if receipt.scanning}<ReadStatus id={receipt.id} />
			{:else if receipt.readState === 'failed'}<p class="dim">The app could not read this photo. Open it to read it again.</p>
			{:else if receipt.kind === 'upi'}<UpiCard {receipt} txn={t} />
			{:else}<KindBody {receipt} txn={t} compact />{/if}
			{#if receipt.kind !== 'upi' || receipt.scanning || receipt.readState === 'failed'}<Button small kind="quiet" icon="image" onclick={() => store.openViewer(receipt.id)}>Open the {kindOf(receipt).id === 'bill' ? 'bill' : 'photo'}</Button>{/if}
		</section>
	{:else if receipt}{@render billLine(receipt)}{/if}
	{#each others as o (o.id)}{@render billLine(o)}{/each}

	{#if folds}
		{@render state()}
		{#if !more && (!receipt || receipt.kind === 'upi')}<div class="do">{@render quick()}</div>{/if}
	{:else}{@render doing()}{/if}
</div>
{#if tripping}
	<Sheet title="Add to a trip" sub={name} onclose={() => (tripping = false)}>
		<ul class="bills">{#each trips as x (x.id)}<li><button type="button" onclick={() => { tripping = false; void store.addToTrip(x.id, t.id); }}><Icon name="plane" size={18} /><span class="mi"><b>{x.name}</b>{#if inDays(x)}<span class="dim small">This payment is in its days</span>{/if}</span></button></li>{/each}</ul>
	</Sheet>
{/if}

{#if billShare}<ShareSheet m={billShare} person="" onclose={() => (sharingBill = false)} />{/if}

<style>
	.panel { position: relative; display: grid; grid-template-columns: minmax(0, 1fr); gap: 12px; min-width: 0; padding: 8px var(--row-px) 12px 60px; container-type: inline-size; animation: open 180ms var(--ease); }
	.panel.side { padding: 0; animation: open 90ms linear; }
	@keyframes open { from { opacity: 0; } }
	header { display: flex; align-items: flex-start; gap: 12px; }
	.who { flex: 1; min-width: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 2px; }
	h2 { margin: 0; font-size: 18px; font-weight: 700; line-height: 1.3; }
	.amt { font-size: 24px; font-weight: 700; line-height: 1.25; }
	.when { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 5px; color: var(--dim-2); font-size: 13px; }
	.tag { padding: 1px 8px; border-radius: var(--r-pill); background: var(--pending-container); color: var(--pending); font-size: 12px; font-weight: 600; }
	.cats { list-style: none; margin: 0; padding: 0; }
	.cats li { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 8px; min-height: 32px; font-size: 13px; }
	.head { display: flex; align-items: center; justify-content: space-between; gap: 12px; min-height: 44px; }
	.incat { display: flex; align-items: center; gap: 8px; min-width: 0; color: var(--dim-1); font-size: 14px; font-weight: 600; overflow-wrap: anywhere; }
	.incat.none { color: var(--pending); }
	.morebtn { flex: none; display: inline-flex; align-items: center; gap: 6px; min-height: 36px; padding: 0 12px; border-radius: var(--r-md); background: var(--chip); font-size: 13px; font-weight: 700; }
	@media (hover: hover) { .morebtn:hover { background: var(--chip-hover); } }
	@media (pointer: coarse) { .morebtn { position: relative; min-height: 32px; padding: 0 10px; } .morebtn::after { content: ''; position: absolute; inset: -6px 0; } }
	.edit { display: grid; grid-template-columns: minmax(0, 1fr); gap: 12px; min-width: 0; padding-bottom: 12px; border-bottom: 1px solid var(--sep); }
	.note { display: flex; align-items: flex-start; gap: 10px; padding: 4px 12px; border-radius: var(--r-md); background: color-mix(in srgb, var(--mark-note) 12%, var(--surface)); font-size: 15px; }
	.note > :global(svg) { margin-top: 7px; }
	@media (pointer: coarse) { .note > :global(svg) { margin-top: 13px; } }
	.note > div { flex: 1; min-width: 0; }
	.note.empty { background: none; padding-left: 0; }
	.paperside { padding-top: 0; border-top: 0; justify-items: start; }
	.paperside > :global(article) { width: 100%; }
	.facts { margin: 0; display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 6px 16px; align-items: baseline; }
	dt { color: var(--dim-2); font-size: 13px; }
	dd { margin: 0; min-width: 0; font-size: 14px; }
	.cat { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; }
	.sr { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
	.rev { grid-column: 2; }
	.pick { --picker-bg: var(--surface); }
	section { display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; min-width: 0; padding-top: 8px; border-top: 1px solid var(--sep); }
	.top { display: flex; align-items: center; justify-content: space-between; gap: 8px; min-height: 36px; }
	h3 { margin: 0; color: var(--dim-1); font-size: 13px; font-weight: 700; }
	.acts { display: flex; flex-wrap: wrap; align-items: center; gap: 4px; }
	@media (pointer: coarse) { .acts { row-gap: 12px; } }
	.dim { color: var(--dim-2); }
	.small { font-size: 13px; }
	p { margin: 0; overflow-wrap: anywhere; }
	.do { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
	.do > :global(.menu-host) { margin-left: auto; }
	.do:not(:has(*)) { display: none; }
	.ontrip { display: flex; align-items: center; gap: 8px; font-size: 14px; font-weight: 600; }
	.ontrip a { min-width: 0; overflow-wrap: anywhere; }
	.bills { list-style: none; margin: 0; padding: 0; display: grid; gap: 4px; }
	.bills button { width: 100%; display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 8px; border-radius: var(--r-md); background: var(--chip); text-align: left; }
	@media (hover: hover) { .bills button:hover { background: var(--chip-hover); } }
	.bills img { width: 40px; height: 40px; border-radius: var(--r-sm); object-fit: cover; flex: none; }
	.mi { flex: 1; min-width: 0; display: grid; overflow-wrap: anywhere; }
	.other { width: 100%; display: flex; align-items: center; gap: 9px; min-height: 44px; padding: 0 12px; border-radius: var(--r-md); background: var(--chip); font-size: 14px; text-align: left; }
	.other > span { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	@media (hover: hover) { .other:hover { background: var(--chip-hover); } }
	.offer { display: grid; gap: 6px; margin-top: 6px; padding: 10px 12px; border-radius: var(--r-md); background: var(--accent-container); color: var(--accent-text); font-size: 13px; font-weight: 500; }
	.offer.warn { margin: 0; background: var(--pending-container); color: var(--fg); }
	.pair { font-weight: 600; }
	.dropping { outline: 2px dashed var(--accent); outline-offset: 4px; border-radius: var(--r-md); }
	.dropzone { position: absolute; inset: 0; z-index: 5; display: grid; place-items: center; border-radius: var(--r-md); background: color-mix(in srgb, var(--accent) 12%, var(--surface)); color: var(--accent-text); font-weight: 700; pointer-events: none; }
	@container (min-width: 560px) { .facts { grid-template-columns: auto minmax(0, 1fr) auto; } .side .rev { grid-column: 3; grid-row: 1; } .facts dd:not(.rev) { grid-column: 2; } .facts dt { grid-column: 1; } }
	@media (max-width: 639px) { .panel:not(.side) { padding-left: var(--row-px); } }
	.asking { display: inline-flex; align-items: center; gap: 6px; width: fit-content; padding: 4px 10px; border-radius: 999px; background: var(--accent-container); color: var(--accent-text); font-size: 12px; font-weight: 600; }
	.asking :global(svg) { animation: pulse 1.4s ease-in-out infinite; }
	@keyframes pulse { 50% { opacity: 0.35; } }
	@media (prefers-reduced-motion: reduce) { .asking :global(svg) { animation: none; } }
	.aiwhy { display: flex; gap: 8px; align-items: flex-start; margin: 0; padding: 8px 12px; border-radius: var(--r-md); background: var(--chip); color: var(--dim-1); font-size: 13px; line-height: 1.45; }
	.aiwhy :global(svg) { flex: none; margin-top: 2px; color: var(--accent-text); }
	.aiwhy b { color: var(--fg); font-weight: 600; }
</style>
