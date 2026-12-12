<script lang="ts">
	import Icon from '#lib/ui/Icon.svelte';
	// What opens for one transaction: the details, the "Explain" card, or the
	// edit panel (name, category, note). Under the row on narrow screens, in
	// the side panel on wide ones. FEATURES §10.4, §10.7, §10.9.
	import { untrack } from 'svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import CategoryPicker from './CategoryPicker.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import { slide } from 'svelte/transition';
	import BillSlip from '#lib/receipts/BillSlip.svelte';
	import { replay, glide } from '#lib/motion.ts';
	import { lineShares, personInitials, splitColor } from '#lib/split/maths.ts';
	import { shareModel } from '#lib/split/share.ts';
	import ShareSheet from '#lib/split/ShareSheet.svelte';
	import RefundSect from './RefundSect.svelte';

	let { t, side = false }: { t: any; side?: boolean } = $props();

	const name = $derived(M.transactionDisplayName(t, store.merchantNames));
	const account = $derived(M.accountChipText(t, store.cardOverviews, store.accountNames));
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
	// With both a split and a bill, one shows at a time; a person picked (chip, circle or bar) lights up their lines.
	let view = $state<'split' | 'bill'>('split');
	let sharing = $state(false);
	let focusP = $state<string | null>(null);
	let focusLine = $state<number | null>(null);
	let hoverSeg = $state<{ line: number; name: string; amount: number; pct: number } | null>(null);
	function pickP(n: string, line: number | null = null) {
		if (focusP === n && (focusLine === line || line === null)) { focusP = null; focusLine = null; return; }
		focusP = n;
		focusLine = line;
	}
	const shareOf = (n: string) => (n === 'You' ? split?.myShare : (split?.people ?? []).find((p: any) => p.person === n)?.share) ?? 0;
	// A credit of about that amount within 60 days after the payment (a friend paying back), else cash.
	function creditFor(share: number) {
		const end = new Date(t.date);
		end.setDate(end.getDate() + 60);
		const until = end.toISOString().slice(0, 10);
		return store.transactions.find((x: any) => x.amount > 0 && x.date >= t.date && x.date <= until && Math.abs(x.amount - share) < 1) ?? null;
	}
	const settledOf = (n: string) => (split?.people ?? []).find((p: any) => p.person === n)?.settled ?? false;
	const rs = (n: number) => '₹' + M.formatGrouped(Math.round((Number(n) || 0) * 100) / 100);

	// Bill (receipt) on this payment: open it, link one, or type the lines.
	const receipt = $derived(store.receiptByTxn[t.id] ?? null);
	const sm = $derived(split ? shareModel(M.transactionDisplayName(t, store.merchantNames), M.formatFullDate(t.date), split, receipt) : null);
	// Bills are edited only in the view-bill page (/receipts). The row can link, unlink or add a photo.
	let billMode = $state<'' | 'link'>('');
	const dayDiff = (a: string, b: string) => Math.abs((new Date(a).getTime() - new Date(b).getTime()) / 86_400_000);
	const nearby = $derived(
		store.receipts
			.filter((r: any) => r.state === 'unmatched')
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
	let slipOpen = $state(false);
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

	function saveEdit() {
		if ((store.merchantNames[t.groupKey] || '') !== nameText.trim() && t.groupKey) store.rename(t.groupKey, nameText);
		if (noteText.trim() !== (note || remark || '').trim()) store.setNote(t.id, noteText);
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
			<span class="when">{M.formatFullDate(t.date)} · {account}</span>
		</div>
		<div class="tabs" use:glide={{ active: '.tab.on', bg: 'var(--fill-selected)', radius: 'var(--radius)' }}>
			<button class="tab" class:on={!editing && !info} aria-pressed={!editing && !info} onclick={() => { store.editId = null; store.infoId = null; }}>Details</button>
			<button class="tab" class:on={info} aria-pressed={info} onclick={() => store.explain(t.id)}>Explain</button>
		</div>
	{/if}

	<!-- Review: you checked this row's name and category (R on desktop). -->
	{#if store.cashewTracks && !store.wide}
		<!-- phone: the mark on the row says it -->
	{:else if store.cashewTracks}
		<!-- in Cashew or not is found by the sync, never set by hand -->
		<div class="rev" class:done={t.inCashew === true}>
			{#if t.inCashew === true}<span class="rev-ok">✓ In Cashew</span>
			{:else if t.cashewEdited}<span class="rev-q">Changed after it went to Cashew{t.cashewEdited === 'changed' ? ': Cashew still has the old rows' : ': the next sync sends the change'}</span>
			{:else if t.cashewMissing}<span class="rev-q">Cashew does not have it: the widget's check sends it again</span>
			{:else}<span class="rev-q">Not in Cashew yet: the next sync sends it</span>{/if}
		</div>
	{:else}
	<div class="rev" class:done={t.tracked}>
		{#if t.tracked}
			<span class="rev-ok">✓ Reviewed</span>
			<button class="link quiet-rev" onclick={() => store.setReviewed([t.id], false)}>Undo</button>
		{:else}
			<span class="rev-q">Name and category look right?</span>
			<button class="rev-btn" onclick={() => (store.reviewRun && store.openId === t.id ? store.reviewNext(t.id) : store.setReviewed([t.id], true))}>Mark reviewed</button>
		{/if}
	</div>
	{/if}

	{#if editing}
		<div class="edit" role="group" aria-label="Edit {name}">
			<label class="field">
				<span class="label">Name</span>
				<!-- svelte-ignore a11y_autofocus -->
				<input
					bind:value={nameText}
					list={listId}
					placeholder={t.counterparty || t.merchant}
					autocomplete="off"
					autofocus
					onkeydown={(e) => {
						if (e.key === 'Enter') saveEdit();
						if (e.key === 'Escape') store.editId = null;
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
					}}
				></textarea>
			</label>
			<div class="buttons">
				<button class="btn primary" onclick={saveEdit}>Save</button>
				<button class="btn" onclick={() => (store.editId = null)}>Cancel</button>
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
			{#if note || (remark && showMore)}
				<div class="sect note-sect">
					<div class="sect-head"><span class="lbl">{note ? 'Note' : 'Bank remark'}</span></div>
					<p class="note-text">{note || remark}</p>
				</div>
			{/if}

			{#if split && receipt}
				<div class="switch" role="tablist" aria-label="Split or bill">
					<button role="tab" aria-selected={view === 'split'} class:on={view === 'split'} onclick={() => (view = 'split')}>Split · {split.people.length + 1}</button>
					<button role="tab" aria-selected={view === 'bill'} class:on={view === 'bill'} onclick={() => (view = 'bill')}>Bill</button>
				</div>
			{/if}
			{#if split && t.amount < 0 && !isLeg && !(receipt && view === 'bill')}
				<div class="sect split-sect">
					{#if split}
						<div class="sect-head">
							<span class="lbl">{receipt ? 'Who had what' : 'Split · ' + (split.people.length + 1)}</span>
							<span class="acts"><button class="link" onclick={() => (sharing = true)}>Share</button><a class="link" href="/split/{t.id}">Edit split</a></span>
						</div>
						<p class="split-line">mine <b class="num">{rs(split.myShare)}</b> of {rs(split.paid)}{#if split.owed > 0.005} · <span class="owed">{rs(split.owed)} owed</span>{:else} · all paid back ✓{/if}</p>
						{#if !receipt}
							<ul class="shares" aria-label="Who shares">
								{#each split.people as p (p.person)}
									{@const c = p.settled ? null : creditFor(p.share)}
									<li>
										<span class="pc" style="background:{splitColor(p.person, splitOrder)}">{personInitials(p.person)}</span>
										<span class="sh-nm">{p.person}</span>
										<span class="num">{rs(p.share)}</span>
										{#if p.settled}
											<span class="sh-st ok">paid back ✓</span><button class="link sh-act" onclick={() => store.unsettleSplit(t.id, p.person)}>Undo</button>
										{:else}
											<span class="sh-st">owes</span><button class="link sh-act" title={c ? 'The credit on ' + M.formatShortDate(c.date) : 'Paid in cash'} onclick={() => store.settleSplit(t.id, p.person, c?.id ?? '')}>{c ? `Paid back ${M.formatShortDate(c.date)}?` : 'Mark paid'}</button>
										{/if}
									</li>
								{/each}
							</ul>
						{/if}
						{#if receipt && split.detail}
							<ul class="who-had" class:focusing={!!focusP}>
								{#each (receipt.items ?? []).filter((i: any) => Number(i.amount) > 0) as it (it.line)}
									{@const sh = lineShares(split.detail, it.line, it.amount)}
									{@const mineHere = focusP ? sh.find((x: any) => x.name === focusP) : null}
									{@const show = hoverSeg && hoverSeg.line === it.line ? hoverSeg.name : focusP && mineHere ? focusP : null}
									{@const sx = show ? sh.find((x: any) => x.name === show) : null}
									<li class:has={!!mineHere} class:off={focusP && !mineHere}>
										<span class="wh-nm">{it.description}</span>
										<span class="circles">
											{#each sh.slice(0, 3) as x (x.name)}<button class="pc" class:on={focusP === x.name} style="background:{splitColor(x.name, splitOrder)}" title="{x.name}: {rs(x.amount)} ({x.pct}%)" aria-label="{x.name}: {rs(x.amount)}" onclick={() => pickP(x.name, it.line)}>{x.name === 'You' ? 'Y' : personInitials(x.name)}</button>{/each}
											{#if sh.length > 3}<button class="pc more" title={sh.slice(3).map((x: any) => `${x.name}: ${rs(x.amount)}`).join('\n')} >+{sh.length - 3}</button>{/if}
										</span>
										<span class="num">{#if mineHere}<span class="fa">{rs(mineHere.amount)}</span> <span class="dim3">of</span> {/if}{rs(it.amount)}</span>
										<span class="under" class:big={!!sx} role="group" aria-label="Shares of {it.description}">
											{#each sh as x (x.name)}<button class="seg" class:on={sx?.name === x.name} class:faded={!!sx && sx.name !== x.name}
												style="flex:{x.amount};background:{splitColor(x.name, splitOrder)}" aria-label="{x.name}: {rs(x.amount)}, {x.pct}%"
												onmouseenter={() => (hoverSeg = { line: it.line, ...x })} onmouseleave={() => (hoverSeg = null)}
												onclick={() => pickP(x.name, it.line)}>{#if sx?.name === x.name && x.pct >= 30}<span class="in">{rs(x.amount)} · {x.pct}%</span>{/if}</button>{/each}
											{#if sx && sx.pct < 30}<span class="out">{rs(sx.amount)} · {sx.pct}%</span>{/if}
										</span>
										{#if sx && (sx.name !== focusP || focusLine === it.line)}
											<span class="who-line"><i style="background:{splitColor(sx.name, splitOrder)}"></i><b>{sx.name === 'You' ? 'You' : sx.name.split(' ')[0]}</b>{rs(shareOf(sx.name))} in all{#if sx.name !== 'You'} · {settledOf(sx.name) ? 'paid back' : 'owes'}{/if}{#if focusP}<button class="tip-x" aria-label="Clear" onclick={() => { focusP = null; focusLine = null; }}>×</button>{/if}</span>
										{/if}
									</li>
								{/each}
								{#if sm && Math.abs(sm.extras) >= 0.01}
									{@const xs = sm.sharing.map((n) => ({ name: n, amount: sm.extraEach, pct: Math.round(1000 / sm.sharing.length) / 10 }))}
									{@const fx = focusP ? xs.find((x) => x.name === focusP) : null}
									{@const hx = hoverSeg && hoverSeg.line === -1 ? xs.find((x) => x.name === hoverSeg?.name) : null}
									{@const sx = hx ?? fx}
									<li class="tax" class:off={focusP && !fx}>
										<span class="wh-nm">{sm.extras < 0 ? 'Discount' : 'Tax and charges'}<span class="dim3"> · {sm.sharing.length === 1 ? 'yours' : 'split by ' + sm.sharing.length}</span></span>
										<span></span>
										<span class="num">{#if fx}<span class="fa">{rs(fx.amount)}</span> <span class="dim3">of</span> {/if}{rs(sm.extras)}</span>
										<span class="under" class:big={!!sx} role="group" aria-label="Shares of tax and charges">
											{#each xs as x (x.name)}<button class="seg" class:on={sx?.name === x.name} class:faded={!!sx && sx.name !== x.name}
												style="flex:1;background:{splitColor(x.name, splitOrder)}" aria-label="{x.name}: {rs(x.amount)}"
												onmouseenter={() => (hoverSeg = { line: -1, ...x })} onmouseleave={() => (hoverSeg = null)}
												onclick={() => pickP(x.name, -1)}>{#if sx?.name === x.name && x.pct >= 30}<span class="in">{rs(x.amount)} · {x.pct}%</span>{/if}</button>{/each}
											{#if sx && sx.pct < 30}<span class="out">{rs(sx.amount)} · {sx.pct}%</span>{/if}
										</span>
										{#if sm.extrasParts.length}<span class="parts">{sm.extrasParts.map((p) => `${p.label} ${rs(p.amount)}`).join(' · ')}</span>{/if}
									</li>
								{/if}
							</ul>
						{/if}
					{/if}
				</div>
			{/if}

			{#if sharing && sm}<ShareSheet m={sm} person={focusP ?? ''} onclose={() => (sharing = false)} />{/if}
			{#if receipt && !(split && view === 'split')}
				<div class="sect">
					<div class="sect-head">
						<span class="lbl">Bill</span>
						<span class="acts">
							<!-- QA R2-5: away from Open, and a second tap to confirm. -->
							{#if !split}<a class="split-ic" href="/split/{t.id}" title="Split with friends (import from Cashew inside)" aria-label="Split with friends"><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="9" cy="8" r="3" /><circle cx="17" cy="9" r="2.5" /><path d="M3.5 19c.6-3 2.8-5 5.5-5s4.9 2 5.5 5M15 14.2c2.6-.3 4.8 1.4 5.5 4.8" /></svg></a>{/if}
							{#if showMore}<button class="link unlink" class:armed={unlinkArmed} onclick={() => unlink(receipt.id)}>{unlinkArmed ? 'Tap again to unlink' : 'Unlink'}</button>{/if}
							{#if !side}<a class="link" href="/receipts?id={receipt.id}">Open</a>{/if}
						</span>
					</div>
					{#if side || slipOpen}
						<a class="slip-link" href="/receipts?id={receipt.id}" aria-label="Open the bill to edit it" transition:slide={{ duration: 200 }}>
							<BillSlip {receipt} readonly />
						</a>
					{/if}
					{#if !side}
						<button class="bill-sum" aria-expanded={slipOpen} onclick={() => (slipOpen = !slipOpen)}>
							<span class="bs-name">{receipt.merchant || 'Bill'}</span>
							<span class="dim3">{(receipt.items ?? []).length} item{(receipt.items ?? []).length === 1 ? '' : 's'}</span>
							<span class="num">₹{M.formatGrouped(Math.abs(Number(receipt.total) || 0))}</span>
							<span class="chev" class:up={slipOpen} aria-hidden="true">›</span>
						</button>
					{:else}
						<p class="dim3 slip-note">To change the bill, open it. <a class="link" href="/receipts?id={receipt.id}">Open bill</a></p>
					{/if}
				</div>
			{:else if !receipt && t.amount < 0 && !isLeg}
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
							<label class="link">Add photo<input type="file" accept="image/jpeg,image/png,image/webp" hidden onchange={onPick} /></label>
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
			<RefundSect {t} />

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
	.note-text {
		margin: 2px 0 8px;
		padding: 10px 12px;
		border-radius: 12px;
		background: color-mix(in srgb, var(--mark-note, var(--accent)) 12%, var(--raised));
		border-left: 3px solid var(--mark-note, var(--accent));
		color: var(--fg);
		font-size: 14px;
		line-height: 1.45;
		white-space: pre-wrap;
		overflow-wrap: anywhere;
	}
	.slip-note { margin: 4px 0 0; }
	.bill-sum, .more-btn {
		display: flex; align-items: baseline; gap: 10px; width: 100%;
		background: var(--surface-2, rgba(127, 127, 127, 0.08)); border: 0; border-radius: 12px;
		padding: 10px 12px; color: inherit; font: inherit; text-align: left; cursor: pointer;
	}
	.bill-sum .bs-name { font-weight: 600; flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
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
		font-size: 26px;
		font-weight: 700;
		white-space: nowrap;
	}
	.when {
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
	.acts .split-ic + .unlink { margin-left: 0; }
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
	.slip-link {
		display: block;
		min-width: 0;
		margin-top: 6px;
		text-decoration: none;
		color: inherit;
		border-radius: 10px;
		transition: transform var(--t-fast) var(--ease-out);
	}
	.slip-link:hover {
		transform: translateY(-1px);
	}
	.pick button {
		display: flex;
		align-items: flex-start;
		gap: 10px;
		padding: 8px;
		border-radius: 10px;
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
		border-radius: 8px;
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
		border-radius: 99px;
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
		border-radius: 12px;
	}
	.dropzone {
		position: absolute;
		inset: 0;
		z-index: 5;
		display: grid;
		place-items: center;
		border-radius: 12px;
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
		border-radius: 12px;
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
	.switch { display: inline-flex; margin: 4px 0 2px; padding: 2px; border-radius: 999px; background: var(--fill-normal); border: 1px solid var(--border-normal); }
	.switch button { border: 0; background: transparent; color: var(--dim-2); font: inherit; font-size: var(--fs-caption); font-weight: 700; padding: 4px 14px; border-radius: 999px; cursor: pointer; transition: background .15s, color .15s; }
	.switch button.on { background: var(--fg); color: var(--bg, #111); }
	.who-had { list-style: none; margin: 4px 0 0; padding: 0; }
	.who-had li { transition: opacity .15s; }
	.who-had li.off { opacity: .35; }
	.fa { color: var(--fg); font-weight: 700; }
	.who-had li { position: relative; }
	.seg { border: 0; padding: 0; min-width: 2px; height: 100%; cursor: pointer; transition: opacity .15s, transform .15s; transform-origin: center; }
	.under { transition: height 180ms var(--ease-out), padding 180ms; }
	.under.big { height: 18px; padding: 4px 0; align-items: center; }
	.under.big .seg { height: 6px; border-radius: 3px; }
	.under.big .seg.on { height: 18px; border-radius: 9px; }
	.seg { display: flex; align-items: center; justify-content: center; overflow: hidden; touch-action: manipulation; }
	.seg .in { padding: 0 6px; color: #111; font-family: var(--mono); font-size: 10px; font-weight: 800; white-space: nowrap; }
	.under .out { flex: none; margin-left: 6px; font-family: var(--mono); font-size: 10px; font-weight: 700; color: var(--fg); white-space: nowrap; }
	.tax .wh-nm { color: var(--dim-1); }
	.parts { grid-column: 1 / -1; color: var(--dim-3); font-size: 11px; }
	.split-ic { display: inline-grid; place-items: center; align-self: center; width: 28px; height: 28px; margin: -4px 0; border-radius: 10px; color: var(--dim-1); transition: background 120ms, color 120ms; touch-action: manipulation; }
	.split-ic:hover { background: var(--fill-hover); color: var(--accent-text); }
	.split-ic svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; }
	.split-ic.inline { order: 9; margin: 0 0 0 auto; }
	.rec-ok { color: var(--credit); }
	.shares { list-style: none; margin: 6px 0 0; padding: 0; }
	.shares li { display: grid; grid-template-columns: auto minmax(0, 1fr) auto auto auto; align-items: center; gap: 8px; min-height: 34px; border-top: 1px solid var(--sep); font-size: 13px; }
	.shares .pc { margin: 0; cursor: default; }
	.sh-nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.sh-st { color: var(--dim-2); font-size: 11px; }
	.sh-st.ok { color: var(--credit); }
	.sh-act { font-size: 12px; }
	.trip-pick { display: flex; align-items: center; gap: 10px; }
	.trip-pick select { height: 34px; padding: 0 10px; border: 0; border-radius: 10px; background: var(--chip); color: var(--fg); font: inherit; font-size: 13px; }
	.rev { display: flex; align-items: center; justify-content: space-between; gap: 10px; margin: 8px 0 2px; padding: 6px 6px 6px 12px; border-radius: 12px; background: var(--accent-container); }
	.rev.done { background: none; padding: 0; margin: 6px 0 0; }
	.rev-q { font-size: 13px; color: var(--accent-text); }
	.rev-ok { font-size: 12px; font-weight: 600; color: var(--credit); }
	.rev-btn { min-height: 40px; padding: 0 14px; border: 0; border-radius: 10px; background: var(--accent); color: var(--on-accent, #1d1305); font: inherit; font-size: 13px; font-weight: 700; cursor: pointer; }
	.quiet-rev { color: var(--dim-2) !important; font-weight: 600; }
	.who-line { grid-column: 1 / -1; display: flex; align-items: center; gap: 6px; font-size: 11px; color: var(--dim-2); }
	.who-line b { color: var(--fg); font-weight: 600; }
	.who-line i { width: 8px; height: 8px; border-radius: 50%; }
	.seg.faded { opacity: .3; }
	.tip-x { margin-left: 4px; border: 0; background: none; color: var(--dim-2); cursor: pointer; font: inherit; }
	.who-had li { display: grid; grid-template-columns: 1fr auto auto; gap: 2px 8px; align-items: center; padding: 4px 0; font-size: 12px; }
	.wh-nm { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.circles { display: inline-flex; align-items: center; flex-wrap: nowrap; padding-left: 4px; }
	.pc { box-sizing: border-box; line-height: 1; vertical-align: middle; flex: none; padding: 0; cursor: pointer; transition: transform .12s; display: inline-grid; place-items: center; width: 18px; height: 18px; margin-left: -4px; border-radius: 50%; border: 2px solid var(--bg, #111); color: #111; font-size: 8px; font-weight: 700; }
	.pc.more { width: auto; min-width: 18px; height: 18px; padding: 0 5px; font-size: 9px; border-radius: 9px; background: var(--fill-normal); color: var(--dim-1, var(--fg)); }
	.pc:hover, .pc.on { transform: translateY(-2px) scale(1.15); z-index: 1; }
	.under { grid-column: 1 / -1; display: flex; gap: 1px; height: 3px; padding: 3px 0; box-sizing: content-box; }
</style>
