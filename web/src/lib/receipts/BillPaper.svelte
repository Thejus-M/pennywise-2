<script lang="ts">
	import ReadStatus from './ReadStatus.svelte';
	import { grouped } from '#lib/format.ts';
	import Button from '#lib/ui/Button.svelte';
	// The text bill, one look everywhere: the shop, when and where, every item,
	// the charges and taxes under them, the total, and whether it all adds up.
	// With `editable`, a click on any value changes it in place (InlineEdit) and
	// each change saves at once with Undo. `arrange` adds the marks that remove a
	// line and the rows that add one. The sums come only from `slipLines`.
	import { store, M } from '#lib/store.svelte.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import ItemThumb from '#lib/ui/ItemThumb.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import CategoryPicker from '#lib/sections/CategoryPicker.svelte';
	import { lineShares, personInitials, splitColor } from '#lib/split/maths.ts';
	import PartPills from '#lib/split/PartPills.svelte';
	import { itemParts } from '#lib/split/pills.ts';
	import { wholeParts } from '#lib/split/state.ts';
	import { buzz, collapse } from '#lib/motion.ts';
	import InlineEdit from '#lib/ui/InlineEdit.svelte';
	import { km } from './kinds.ts';
	import { checkLine, parseAmount, receiptNotes, slipLines } from './bill-lines.ts';
	import { billCategory, countedCategory, itemDiscount, savedOn, sumsHold } from './bill-list.ts';
	import type { BillOp, HeadField, ItemField, TaxKey } from './bill-patch.ts';

	let {
		receipt,
		txn = null,
		editable = false,
		picks = false,
		arrange = false,
		compact = false,
		bare = false,
		active = $bindable(null),
		onsplit,
		ontoggle,
		toggleLabel = 'Show the table'
	}: {
		receipt: any;
		txn?: any;
		editable?: boolean;
		/** The category of an item can be picked, also where the rest is only shown. */
		picks?: boolean;
		arrange?: boolean;
		/** A peek: long bills fold after a few items. */
		compact?: boolean;
		/** Only the lines and sums: the ticket above it has the rest. */
		bare?: boolean;
		/** The person whose part of the bill is lit. */
		active?: string | null;
		onsplit?: () => void;
		ontoggle?: () => void;
		toggleLabel?: string;
	} = $props();

	const FOLD = 8;
	let unfolded = $state(false);
	const items = $derived<any[]>(receipt.items ?? []);
	const shownItems = $derived(compact && !unfolded && items.length > FOLD + 2 ? items.slice(0, FOLD) : items);
	const s = $derived(slipLines(receipt));
	const check = $derived(checkLine(s));
	const holds = $derived(sumsHold(receipt));
	const itemsLine = $derived(s.lines.find((l) => l.kind === 'sub'));
	/** On the short ticket in a payment: all charges in one line, open with a tap. Null: they show as always. */
	const extra = $derived.by(() => {
		const total = s.printed ?? receipt.total;
		// A sum that does not hold is no fee: then the lines tell what is missing.
		if (!holds || !bare || !compact || editable || total == null || itemsLine?.amount == null) return null;
		const n = Math.round((Number(total) - Number(itemsLine.amount)) * 100) / 100;
		return Math.abs(n) < 0.01 ? null : n;
	});
	let sumsOpen = $state(false);
	const saved = $derived(savedOn(receipt));
	const notes = $derived(compact ? [] : receiptNotes(receipt, !s.empty));
	const cat = $derived(billCategory(receipt, txn));
	const anyGst = $derived(items.some((i) => i.gstRate != null));
	const single = $derived(items.length === 1 && items[0].photo && !compact);
	const slabs = $derived(
		(receipt.taxes ?? []).flatMap((t: any) =>
			(['cgst', 'sgst', 'igst', 'cess'] as TaxKey[]).filter((k) => Number(t[k])).map((key) => {
				const rate = Number(t.rate) || 0;
				const shown = key === 'cgst' || key === 'sgst' ? rate / 2 : rate;
				return { rate, key, amount: Number(t[key]), label: (key === 'cess' ? 'Cess' : key.toUpperCase()) + (rate && key !== 'cess' ? ` ${Math.round(shown * 100) / 100}%` : '') };
			})
		)
	);

	const money = (n: number) => grouped(n);
	const rs = (n: number) => '₹' + M.formatGrouped(Math.abs(Number(n) || 0));
	const qtyText = (q: number) => (Number.isInteger(q) ? String(q) : String(Math.round(q * 1000) / 1000));
	const rateOf = (it: any) => (it.rate != null ? Number(it.rate) : (Number(it.amount) || 0) / (Number(it.qty) || 1));

	// ---- saving: one value, one change, with Undo ----
	const save = (ops: BillOp[], text: string) => store.editBill(receipt.id, ops, text);
	const saveHead = (field: HeadField, what: string) => (value: string | number | null) => save([{ op: 'head', field, value }], `${what} saved.`);
	const saveItem = (it: any, field: ItemField, what: string) => (value: string | number | null) => save([{ op: 'item', line: it.line, field, value }], `${what} saved.`);

	// ---- the category of one item ----
	let picking = $state<number | null>(null);
	const split = $derived(txn?.split ?? null);
	/** Also on the short paper in a payment: a tap on the icon, and nothing else, changes there. */
	const canPick = $derived((editable || compact || picks) && (txn ? txn.amount < 0 : receipt.state === 'unmatched'));
	const itemCat = (it: any) => {
		if (split) return countedCategory(receipt, txn, it.line);
		const a = receipt.assign?.[it.line];
		const own = a?.category ? a : it.category ? it : null;
		return own ? { category: own.category, subcategory: own.subcategory ?? '', own: true } : { category: cat.category, subcategory: cat.subcategory, own: false };
	};
	function tapCat(it: any) {
		picking = picking === it.line ? null : it.line;
	}
	function pickCat(line: number, category: string, subcategory: string) {
		picking = null;
		if (split) {
			// Only my part changes its category: who owes what stays.
			return void store.splitCategories(txn.id, receipt.id, items.map((it) => {
				const c = it.line === line ? { category, subcategory } : countedCategory(receipt, txn, it.line);
				const had = split.detail ? (lineShares(split.detail, it.line, Number(it.amount)) as { name: string; amount: number }[]) : [];
				const a = receipt.assign?.[it.line];
				return { line: it.line, category: c.category, subcategory: c.subcategory, people: a?.people ?? had.map((x) => x.name).filter((n) => n !== 'You'), me: a ? a.me !== false : !had.length || had.some((x) => x.name === 'You'), mine: had.length ? (had.find((x) => x.name === 'You')?.amount ?? 0) : a?.me === false ? 0 : Math.max(0, Number(it.amount) || 0) };
			}));
		}
		const picks = items.map((it) => {
			const a = receipt.assign?.[it.line];
			const c = it.line === line ? { category, subcategory } : { category: (a ?? it).category ?? '', subcategory: (a ?? it).subcategory ?? '' };
			return { line: it.line, ...c, people: txn ? [] : (a?.people ?? []), me: txn ? true : a?.me !== false, ...(!txn && a?.mode ? { mode: a.mode, values: a.values } : {}) };
		});
		// A category changes nothing in who pays what.
		void store.assignReceipt(receipt.id, picks, txn ? null : (receipt.assignWhole ?? null));
	}

	// ---- who had what ----
	const waitingPeople = $derived<string[]>(txn ? [] : ([...new Set([...Object.values(receipt.assign ?? {}).flatMap((a: any) => a.people ?? []), ...(receipt.assignWhole?.people ?? [])])] as string[]));
	/** What each one pays once the payment is linked: tax and charges follow the items. */
	const waitingShares = $derived.by<{ name: string; amount: number }[]>(() => {
		const total = Math.abs(Number(receipt.total) || 0);
		if (!waitingPeople.length || !total) return [];
		if (receipt.assignWhole) {
			const w = wholeParts(receipt.assignWhole, receipt.assignWhole.people, total).amounts;
			return ['You', ...receipt.assignWhole.people].map((name: string) => ({ name, amount: w[name] ?? 0 }));
		}
		const sum: Record<string, number> = {};
		let all = 0;
		for (const it of items) for (const p of Number(it.amount) > 0 ? parts(it) : []) all += (sum[p.name] = (sum[p.name] ?? 0) + p.amount, p.amount);
		return all > 0 ? order.map((name) => ({ name, amount: ((sum[name] ?? 0) * total) / all })) : [];
	});
	/** The eye: categories and parts in words. Kept on this device. */
	let words = $state(typeof localStorage === 'undefined' || localStorage.getItem('pw.billWords') !== '0');
	const wordy = $derived(words && !compact);
	function toggleWords() {
		words = !words;
		try { localStorage.setItem('pw.billWords', words ? '1' : '0'); } catch { /* storage is blocked */ }
		buzz('tap');
	}
	const order = $derived<string[]>(['You', ...(split ? split.people.map((p: any) => p.person) : waitingPeople)]);
	const splitParts = $derived(split ? itemParts(receipt, split) : {});
	function parts(it: any): { name: string; amount: number }[] {
		const amount = Number(it.amount) || 0;
		if (split) return [...(splitParts[it.line] ?? [])].sort((x, y) => order.indexOf(x.name) - order.indexOf(y.name));
		// Shared with somebody: then each item says who had it, also one that is all mine.
		const picks = Object.values(receipt.assign ?? {}) as any[];
		if (txn || !picks.some((a) => a.people?.length)) return [];
		const a = receipt.assign?.[it.line];
		if (!txn && receipt.assignWhole && amount > 0) {
			const w = wholeParts(receipt.assignWhole, receipt.assignWhole.people, amount).amounts;
			return ['You', ...receipt.assignWhole.people].map((name: string) => ({ name, amount: w[name] ?? 0 })).filter((x) => x.amount > 0);
		}
		const who = [...(a?.me === false ? [] : ['You']), ...(a?.people ?? [])];
		if (a?.mode) return (lineShares({ people: a.people, items: [{ line: it.line, people: who, mode: a.mode, values: a.values }] }, it.line, amount) as any[]).filter((x) => x.amount > 0).sort((x, y) => order.indexOf(x.name) - order.indexOf(y.name));
		return who.map((name) => ({ name, amount: amount / who.length }));
	}

	// ---- adding a line ----
	let adding = $state<'' | 'item' | 'fee' | 'tax'>('');
	let addName = $state('');
	let addQty = $state('');
	let addAmount = $state('');
	let addFree = $state(false);
	let addIgst = $state(false);
	let addError = $state('');
	function openAdd(kind: 'item' | 'fee' | 'tax', amount = '') {
		adding = kind;
		addName = '';
		addQty = '';
		addAmount = amount;
		addFree = false;
		addError = '';
	}
	function add(e: Event) {
		e.preventDefault();
		const amount = parseAmount(addAmount);
		if (amount === null || amount < 0) {
			if (!(adding === 'fee' && addFree && !addAmount.trim())) return void (addError = 'Type the amount as a number');
		}
		let done = false;
		if (adding === 'item') {
			if (!addName.trim()) return void (addError = 'Type what was bought');
			done = save([{ op: 'item-add', description: addName, qty: parseAmount(addQty) ?? 1, amount }], 'Item added.');
		} else if (adding === 'fee') done = save([{ op: 'fee-add', label: addName, amount: amount ?? 0, waived: addFree }], 'Charge added.');
		else {
			const rate = parseAmount(addName) ?? 0;
			const half = Math.round((amount ?? 0) * 50) / 100;
			done = save([addIgst ? { op: 'tax-add', rate, igst: amount ?? 0 } : { op: 'tax-add', rate, cgst: half, sgst: Math.round(((amount ?? 0) - half) * 100) / 100 }], 'Tax added.');
		}
		if (done) adding = '';
	}
	const focus = (n: HTMLElement) => n.focus();
	/** A change of bill closes what was open on the last one. */
	$effect(() => {
		void receipt.id;
		picking = null;
		adding = '';
		unfolded = sumsOpen = false;
	});
</script>

{#snippet cut(label: string, run: () => void)}
	{#if arrange}<button type="button" class="cut" aria-label="Remove {label}" title="Remove {label}" onclick={run}><Icon name="close" size={14} /></button>{/if}
{/snippet}

<article class="paper" class:compact class:arrange class:bare class:gst={anyGst} aria-label="Bill of {receipt.merchant || 'the shop'}">
	{#if !bare}<header>
		<h3><InlineEdit value={receipt.merchant} label="Shop" {editable} empty="Add the shop" align={compact ? 'left' : 'center'} onsave={saveHead('merchant', 'Shop')} /></h3>
		{#if ontoggle}<button class="tg" type="button" aria-label={toggleLabel} title={toggleLabel} onclick={ontoggle}><Icon name="down" size={16} /></button>
		{:else if !compact && items.length}<button class="tg" type="button" aria-pressed={words} aria-label={words ? 'Hide categories and parts in words' : 'Show categories and parts in words'} title={words ? 'Hide the details' : 'Show the details'} onclick={toggleWords}><Icon name={words ? 'eye' : 'eyeoff'} size={18} /></button>{/if}
		<p class="facts">
			{#if receipt.date || arrange}<span><Icon name="calendar" size={13} /><InlineEdit value={receipt.date} text={receipt.date ? M.formatDate(receipt.date) : ''} kind="date" label="Date" {editable} empty="Add the date" onsave={saveHead('date', 'Date')} /></span>{/if}
			{#if receipt.time || arrange}<span><Icon name="clock" size={13} /><InlineEdit value={receipt.time} text={receipt.time ? M.formatClock(receipt.time) : ''} kind="time" label="Time" {editable} empty="Time" allowEmpty onsave={saveHead('time', 'Time')} /></span>{/if}
			{#if receipt.platform || arrange}<span><Icon name="store" size={13} /><InlineEdit value={receipt.platform} label="Bought through" {editable} empty="Bought through" allowEmpty onsave={saveHead('platform', 'Platform')} /></span>{/if}
			{#if receipt.orderId || arrange}<span><Icon name="hash" size={13} /><InlineEdit value={receipt.orderId} label="Order number" {editable} empty="Order number" allowEmpty onsave={saveHead('order_id', 'Order number')} /></span>{/if}
			{#if receipt.invoiceNo}<span><Icon name="receipt" size={13} /><InlineEdit value={receipt.invoiceNo} label="Bill number" {editable} allowEmpty onsave={saveHead('invoice_no', 'Bill number')} /></span>{/if}
		</p>
	</header>{/if}

	{#if items.length}
		{#if !bare}<div class="rule"></div>{/if}
		<div class="row head" aria-hidden="true"><span class="d">Item</span><span class="q">Qty</span><span class="r">Rate</span>{#if anyGst}<span class="g">GST</span>{/if}<span class="a">Amount</span></div>
	{/if}
	{#each shownItems as it (it.line)}
		{@const c = itemCat(it)}
		{@const off = itemDiscount(it)}
		{@const who = parts(it)}
		{@const mine = active ? who.find((w) => w.name === active) : null}
		{@const nm = it.description || 'Item'}
		{@const q = Number(it.qty) || 1}
		<div class="item" class:single class:dim={!!active && !mine} out:collapse={{ duration: 200 }}>
			<div class="row">
				<span class="d">
					{#if canPick}
						<button type="button" class="pic" aria-label="Category of {nm}: {c.category || 'none'}. Change" title="{c.category || 'No category'}{c.subcategory ? ' › ' + c.subcategory : ''}. Click to change" aria-expanded={picking === it.line} onclick={() => tapCat(it)}>
							{#if it.photo}<ItemThumb id={it.photoId ?? receipt.id} line={it.photoLine ?? it.line} size={single ? 72 : 36} /><i class="badge"><CatAvatar category={c.category} sub={c.subcategory} amount={-1} size={18} badge={false} /></i>
							{:else}<CatAvatar category={c.category} sub={c.subcategory} amount={-1} size={28} />{/if}
						</button>
					{:else}
						<span class="pic">
							{#if it.photo}<ItemThumb id={it.photoId ?? receipt.id} line={it.photoLine ?? it.line} size={single ? 72 : 36} />{:else}<CatAvatar category={c.category} sub={c.subcategory} amount={-1} size={28} />{/if}
						</span>
					{/if}
					<span class="nm">
						<InlineEdit value={it.description} text={nm} label="Name" {editable} onsave={saveItem(it, 'description', 'Name')} />
						<!-- Narrow paper: quantity, rate and people sit in one line under the name. -->
						<span class="sub">
						<span class="under num">
							<InlineEdit value={it.qty} text={qtyText(q)} kind="number" label="Quantity of {nm}" {editable} onsave={saveItem(it, 'qty', 'Quantity')} /> × <InlineEdit value={it.rate ?? rateOf(it)} text={money(rateOf(it))} kind="number" label="Rate of {nm}" {editable} onsave={saveItem(it, 'rate', 'Rate')} />{#if it.gstRate != null || (arrange && anyGst)}<i>GST</i> <InlineEdit value={it.gstRate} text={it.gstRate != null ? it.gstRate + '%' : ''} kind="number" label="GST of {nm}" {editable} empty="add" allowEmpty onsave={saveItem(it, 'gst_rate', 'GST')} />{/if}
						</span>
						{#if off}<span class="off num"><s>₹{money(off.original)}</s> {off.free ? 'FREE' : `−₹${money(off.saved)}`}</span>{/if}
						{#if wordy && c.category}<span class="catw">{c.category}{c.subcategory ? ' › ' + c.subcategory : ''}</span>{/if}
						{#if who.length > 0}
							<PartPills parts={who} {order} qty={q} {active} words={wordy} small={compact} />
						{/if}
						</span>
					</span>
				</span>
				<span class="q"><InlineEdit value={it.qty} text={qtyText(q)} kind="number" label="Quantity of {nm}" {editable} align="right" onsave={saveItem(it, 'qty', 'Quantity')} /></span>
				<span class="r"><InlineEdit value={it.rate ?? rateOf(it)} text={money(rateOf(it))} kind="number" label="Rate of {nm}" {editable} align="right" onsave={saveItem(it, 'rate', 'Rate')} /></span>
				{#if anyGst}<span class="g"><InlineEdit value={it.gstRate} text={it.gstRate != null ? it.gstRate + '%' : ''} kind="number" label="GST of {nm}" {editable} empty="–" allowEmpty align="right" onsave={saveItem(it, 'gst_rate', 'GST')} /></span>{/if}
				<span class="a"><InlineEdit value={it.amount} text={(it.amount < 0 ? '-' : '') + money(Number(it.amount) || 0)} kind="number" signed label="Amount of {nm}" {editable} align="right" onsave={saveItem(it, 'amount', 'Amount')} />{#if mine && who.length > 1}<small class="num" style="color: {splitColor(mine.name, order)}">{rs(mine.amount)}</small>{/if}</span>
				{@render cut(nm, () => save([{ op: 'item-remove', line: it.line }], `${nm} removed.`))}
			</div>
			{#if picking === it.line}
				<div class="pick" transition:collapse={{ duration: 200 }}>
					{#if c.own && cat.category}<button type="button" class="link" onclick={() => pickCat(it.line, '', '')}><Icon name="undo" size={14} /> Same as the bill</button>{/if}
					<CategoryPicker amount={-1} current={c.category} onpick={(a, b) => pickCat(it.line, a, b)} />
				</div>
			{/if}
		</div>
	{/each}
	{#if shownItems.length < items.length}
		<button type="button" class="link more" onclick={() => (unfolded = true)}><Icon name="down" size={14} /> {items.length - shownItems.length} more items</button>
	{/if}
	{#if !items.length && !compact && (receipt.scanning || receipt.readState === 'failed')}
		{#if receipt.scanning}<div class="live"><ReadStatus id={receipt.id} lines /></div>{:else}<p class="none">The photo could not be read. Add the items by hand, or read it again.</p>{/if}
	{/if}

	{#if editable && arrange && adding !== 'item' && !receipt.scanning}
		<button type="button" class="link addrow" onclick={() => openAdd('item')}><Icon name="plus" size={15} /> Item</button>
	{/if}
	{#if adding === 'item'}{@render addForm()}{/if}

	{#if s.lines.length || (editable && arrange)}
		<div class="rule"></div>
		{#if extra !== null}<button type="button" class="more" aria-expanded={sumsOpen} onclick={() => (sumsOpen = !sumsOpen)}><span>{extra < 0 ? 'Taken off' : 'Fees and tax'} <Icon name={sumsOpen ? 'up' : 'down'} size={14} /></span><span class="v">{extra < 0 ? '−' : ''}{money(Math.abs(extra))}</span></button>{/if}
		{#if extra === null || sumsOpen}<div class="sums">
			{#if itemsLine}<div class="sum"><span>{itemsLine.label}</span><span class="v">{money(itemsLine.amount ?? 0)}</span></div>{/if}
			{#if receipt.discount || arrange}
				<div class="sum"><span>Discount{#if s.discountIncluded}<small>in the prices</small>{/if}</span><span class="v good"><InlineEdit value={receipt.discount || null} text={receipt.discount ? '−' + money(receipt.discount) : ''} kind="number" label="Discount" {editable} empty="Add" allowEmpty align="right" onsave={saveHead('discount', 'Discount')} /></span></div>
			{/if}
			{#each (receipt.fees ?? []).filter((f: any) => f.waived || Number(f.amount)) as f, i (f.index ?? i)}
				{@const at = f.index ?? i}
				<div class="sum">
					<span><InlineEdit value={f.label} label="Name of the charge" {editable} onsave={(v) => save([{ op: 'fee', index: at, field: 'label', value: v }], 'Charge saved.')} /></span>
					<span class="v">
						{#if f.waived}{#if f.original}<s>{money(f.original)}</s>{/if} <b class="good">FREE</b>{#if editable && arrange}<button type="button" class="link sm" onclick={() => save([{ op: 'fee', index: at, field: 'waived', value: false }], 'Charge counts again.')}>Charge it</button>{/if}
						{:else}{#if editable && arrange}<button type="button" class="link sm" onclick={() => save([{ op: 'fee', index: at, field: 'waived', value: true }], 'Marked as free.')}>Free</button>{/if}<InlineEdit value={f.amount} text={money(f.amount)} kind="number" label="Amount of {f.label}" {editable} align="right" onsave={(v) => save([{ op: 'fee', index: at, field: 'amount', value: v }], 'Charge saved.')} />{/if}
					</span>
					{@render cut(f.label, () => save([{ op: 'fee-remove', index: at }], `${f.label} removed.`))}
				</div>
			{/each}
			{#each slabs as t (`${t.rate}:${t.key}`)}
				<div class="sum">
					<span>{t.label}{#if s.taxIncluded}<small>in the prices</small>{/if}</span>
					<span class="v"><InlineEdit value={t.amount} text={money(t.amount)} kind="number" label={t.label} {editable} align="right" onsave={(v) => save([{ op: 'tax', rate: t.rate, key: t.key, value: v as number }], 'Tax saved.')} /></span>
					{@render cut(t.label, () => save([{ op: 'tax', rate: t.rate, key: t.key, value: null }], `${t.label} removed.`))}
				</div>
			{:else}
				{#if Number(receipt.tax)}
					<div class="sum"><span>GST{#if s.taxIncluded}<small>in the prices</small>{/if}</span><span class="v"><InlineEdit value={receipt.tax} text={money(receipt.tax)} kind="number" label="GST" {editable} align="right" onsave={(v) => save([{ op: 'tax', rate: 0, key: 'igst', value: v as number }], 'Tax saved.')} /></span></div>
				{/if}
			{/each}
			{#if receipt.roundOff || arrange}
				<div class="sum"><span>Round off</span><span class="v"><InlineEdit value={receipt.roundOff || null} text={receipt.roundOff ? (receipt.roundOff < 0 ? '−' : '') + money(receipt.roundOff) : ''} kind="number" signed label="Round off" {editable} empty="Add" allowEmpty align="right" onsave={saveHead('round_off', 'Round off')} /></span></div>
			{/if}
		</div>{/if}
		{#if editable && arrange && adding !== 'fee' && adding !== 'tax'}
			<div class="adds">
				<button type="button" class="link addrow" onclick={() => openAdd('fee')}><Icon name="plus" size={15} /> Charge</button>
				<button type="button" class="link addrow" onclick={() => openAdd('tax')}><Icon name="plus" size={15} /> Tax</button>
			</div>
		{/if}
	{/if}
	{#if adding === 'fee' || adding === 'tax'}{@render addForm()}{/if}

	<div class="rule solid"></div>
	{#if s.printed != null || receipt.total != null || arrange}<div class="grand">
		<span>Total</span>
		<b><InlineEdit value={s.printed ?? receipt.total} text={s.printed != null ? '₹' + money(s.printed) : ''} kind="number" label="Total" {editable} empty="Add the total" align="right" onsave={saveHead('total', 'Total')} /></b>
	</div>{/if}
	{#if receipt.fuel && !compact}
		<!-- A petrol pump's slip, with what the dashboard photo of the same payment knows. -->
		{@const f = receipt.facts}
		<dl class="fuel">
			{#each [['pump', 'Pump'], ['nozzle', 'Nozzle']] as [k, name] (k)}{#if receipt.fuel[k] || arrange}<div><dt>{name}</dt><dd><InlineEdit value={receipt.fuel[k]} label={name} {editable} empty="Add" allowEmpty onsave={(v) => store.editBill(receipt.id, [{ op: 'block', block: 'fuel', set: { [k]: v } }], `${name} saved.`)} /></dd></div>{/if}{/each}
			{#if f?.trip_tenths != null}<div><dt>Trip meter</dt><dd>{km(f.trip_tenths)} km</dd></div>{/if}
			{#if f?.since}<div><dt>Since {M.formatDate(f.since.on)}</dt><dd>{km(f.since.km_tenths)} km</dd></div>{/if}
			{#if f?.since?.km_per_litre_tenths}<div><dt>About</dt><dd>{km(f.since.km_per_litre_tenths)} km a litre</dd></div>{/if}
		</dl>
	{/if}
	{#if receipt.paymentMethod || saved > 0 || arrange}
		<div class="foot">
			{#if receipt.paymentMethod || arrange}<span><Icon name="card" size={14} /><InlineEdit value={receipt.paymentMethod} text={receipt.paymentMethod ? `Paid by ${receipt.paymentMethod}` : ''} label="Paid by" {editable} empty="Paid by" allowEmpty onsave={saveHead('payment_method', 'Payment method')} /></span>{/if}
			{#if saved > 0}<span class="good"><Icon name="tag" size={14} />You saved <span class="num">{rs(saved)}</span></span>{/if}
		</div>
	{/if}

	{#if !s.empty && !receipt.scanning}
		<div class="check" class:bad={!holds}>
			<Icon name={holds ? 'checkcircle' : 'warning'} size={15} />
			<span>{s.taxDoubtful ? 'These tax lines look wrong as read. Check them against the photo.' : holds ? 'Adds up' : check.text}</span>
			{#if !holds && editable && !!s.computed && (s.gap == null || Math.abs(s.gap) > s.tol)}
				<span class="fixes">
					{#if s.gap != null && s.gap > 0}<button type="button" class="link" onclick={() => openAdd('fee', String(s.gap))}><Icon name="plus" size={14} /> Charge of {rs(s.gap)}</button>{/if}
					<button type="button" class="link" onclick={() => save([{ op: 'use-computed' }], 'Total changed to what the lines add up to.')}><Icon name="calculator" size={14} /> Use {rs(s.computed)} as the total</button>
				</span>
			{/if}
		</div>
	{/if}
	{#if notes.length}<ul class="notes">{#each notes as w (w)}<li>{w}</li>{/each}</ul>{/if}

	{#if split?.people?.length && !compact}
		<div class="rule"></div>
		<section class="split" aria-label="Split">
			{#each [{ person: 'You', share: split.myShare, settled: true }, ...split.people] as p (p.person)}
				<div class="person" class:on={active === p.person}>
					<button type="button" class="pname" aria-pressed={active === p.person} title="Show what {p.person === 'You' ? 'you' : p.person} had" onclick={() => (active = active === p.person ? null : p.person)}>
						<i style="--c: {splitColor(p.person, order)}">{p.person === 'You' ? 'Y' : personInitials(p.person)}</i>{p.person}
					</button>
					<span class="num">{rs(p.share)}</span>
					{#if p.person !== 'You'}
						{#if p.settled}<span class="paid"><Icon name="check" size={13} /> Paid back</span>{#if editable}<button type="button" class="link sm" aria-label="{p.person} has not paid back" onclick={() => store.markPaid(txn, p.person, false)}>Undo</button>{/if}
						{:else if editable}<button type="button" class="link sm" aria-label="{p.person} paid back" onclick={() => store.markPaid(txn, p.person, true)}>Mark paid</button>
						{:else}<span class="owes">owes you</span>{/if}
					{/if}
				</div>
			{/each}
		</section>
	{:else if waitingPeople.length}
		{#if waitingShares.length && !compact}
			<div class="rule"></div>
			<section class="split" aria-label="Split">
				{#each waitingShares as p (p.name)}
					<div class="person" class:on={active === p.name}>
						<button type="button" class="pname" aria-pressed={active === p.name} title="Show what {p.name === 'You' ? 'you' : p.name} had" onclick={() => (active = active === p.name ? null : p.name)}>
							<i style="--c: {splitColor(p.name, order)}">{p.name === 'You' ? 'Y' : personInitials(p.name)}</i>{p.name}
						</button>
						<span class="num">{rs(p.amount)}</span>
					</div>
				{/each}
			</section>
		{/if}
		<p class="none"><Icon name="users" size={14} /> {waitingShares.length && !compact ? 'This split goes onto the payment when the bill is linked.' : `Split with ${waitingPeople.join(', ')} once the payment is linked.`}</p>
	{/if}
</article>

{#snippet addForm()}
	<form class="add" onsubmit={add} transition:collapse={{ duration: 180 }}>
		{#if adding === 'tax'}
			<label class="n"><span>Rate %</span><input class="num" use:focus bind:value={addName} inputmode="decimal" placeholder="5" /></label>
			<label class="n"><span>Tax amount</span><input class="num" bind:value={addAmount} inputmode="decimal" placeholder="0.00" /></label>
			<label class="tick"><input type="checkbox" bind:checked={addIgst} /> IGST (one line, not CGST and SGST)</label>
		{:else}
			<label class="w"><span>{adding === 'item' ? 'Item' : 'Charge'}</span><input use:focus bind:value={addName} placeholder={adding === 'item' ? 'What was bought' : 'Delivery, packing…'} /></label>
			{#if adding === 'item'}<label class="n"><span>Qty</span><input class="num" bind:value={addQty} inputmode="decimal" placeholder="1" /></label>{/if}
			<label class="n"><span>Amount</span><input class="num" bind:value={addAmount} inputmode="decimal" placeholder="0.00" /></label>
			{#if adding === 'fee'}<label class="tick"><input type="checkbox" bind:checked={addFree} /> Free (shown, not charged)</label>{/if}
		{/if}
		<span class="go">
			<Button kind="main" type="submit"><Icon name="check" size={15} /> Add</Button>
			<Button onclick={() => (adding = '')}>Cancel</Button>
		</span>
		{#if addError}<p class="err" role="alert">{addError}</p>{/if}
	</form>
{/snippet}

<style>
	.live { padding: 14px 18px; }
	.fuel { margin: 4px 0 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(96px, 1fr)); gap: 10px 14px; }
	.fuel dt { font-size: 12px; color: var(--dim-2); }
	.fuel dd { margin: 0; font-size: 14px; font-weight: 700; font-variant-numeric: tabular-nums; }
	.paper {
		container-type: inline-size;
		min-width: 0;
		display: grid;
		gap: 8px;
		padding: 18px 18px 14px;
		border-radius: var(--r-lg);
		background: var(--surface);
		box-shadow: inset 0 0 0 1px var(--hairline);
		font-size: 14px;
		line-height: 1.4;
	}
	.paper.bare { background: none; box-shadow: none; }
	.paper.compact { gap: 6px; padding: 10px 14px; font-size: 13px; }
	.compact .sums { gap: 2px; }
	/* The date beside the name while both fit in one line, else under it: the name is never squeezed. */
	.compact header { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 2px 12px; }
	.compact header h3 { flex: 0 1 auto; padding: 0; text-align: left; }
	.compact header .facts { flex: 0 1 auto; min-width: 0; }
	.compact .facts { justify-content: flex-start; gap: 2px 10px; }
	header { position: relative; display: grid; gap: 6px; justify-items: center; }
	h3 { margin: 0; padding: 0 28px; font-size: 17px; font-weight: 750; text-align: center; overflow-wrap: anywhere; min-width: 0; max-width: 100%; }
	.compact h3 { font-size: 15px; }
	.tg { position: absolute; right: -6px; top: -6px; width: 40px; height: 40px; display: grid; place-items: center; border-radius: var(--r-md); color: var(--dim-1); }
	@media (hover: hover) { .tg:hover { background: var(--fill-hover); } }
	.facts { margin: 0; display: flex; flex-wrap: wrap; justify-content: center; gap: 4px 14px; font-size: 12.5px; color: var(--dim-1); }
	.facts > span, .foot > span { display: inline-flex; align-items: center; gap: 5px; min-width: 0; }
	.facts :global(svg), .foot :global(svg) { color: var(--dim-3); }
	.rule { border-top: 1px dashed rgb(var(--fg-rgb) / 0.22); }
	.rule.solid { border-top: 1px solid rgb(var(--fg-rgb) / 0.3); }

	.row { display: grid; grid-template-columns: minmax(0, 1fr) 46px 84px 94px; column-gap: 10px; align-items: start; }
	.gst .row { grid-template-columns: minmax(0, 1fr) 46px 84px 50px 94px; }
	.arrange .row { grid-template-columns: minmax(0, 1fr) 46px 84px 94px 28px; }
	.arrange.gst .row { grid-template-columns: minmax(0, 1fr) 46px 84px 50px 94px 28px; }
	.row > :not(.d):not(.cut) { text-align: right; font-family: var(--mono); font-variant-numeric: tabular-nums; font-size: 0.93em; padding-top: 5px; min-width: 0; }
	.row.head { font-size: 12px; font-weight: 600; color: var(--dim-3); }
	.row.head > :not(.d) { font-family: var(--sans); padding-top: 0; font-size: 1em; }
	.item { padding: 3px 0; transition: opacity var(--t-mid) var(--ease-out); }
	.item.dim { opacity: 0.35; }
	.d { display: flex; align-items: flex-start; gap: 10px; min-width: 0; }
	.pic { position: relative; flex: none; display: grid; border-radius: var(--r-sm); }
	button.pic::after { content: ''; position: absolute; inset: -8px; }
	@media (hover: hover) { button.pic:hover { outline: 2px solid var(--fill-pressed); outline-offset: 2px; } }
	.badge { position: absolute; right: -5px; bottom: -5px; border-radius: 50%; box-shadow: 0 0 0 2px var(--surface); }
	.nm { min-width: 0; display: grid; gap: 1px; justify-items: start; padding-top: 4px; font-weight: 550; }
	.single .nm { font-size: 15px; padding-top: 8px; }
	.under { display: none; font-size: 12px; font-weight: 400; color: var(--dim-2); }
	.under i { font-style: normal; font-family: var(--sans); margin-left: 8px; }
	.a { font-weight: 700; }
	.a small { display: block; font-size: 11.5px; font-weight: 600; }
	.off { font-size: 12px; font-weight: 500; color: var(--credit); }
	s { color: var(--dim-3); font-weight: 400; }
	.sub { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 10px; }
	.catw { flex: 1 0 100%; order: 3; font-size: 12.5px; font-weight: 500; color: var(--dim-1); }
	.pname i {
		width: 20px; height: 20px; display: grid; place-items: center; border-radius: 50%; font-size: 9.5px; font-weight: 750; font-style: normal; letter-spacing: -0.02em;
		background: color-mix(in srgb, var(--c) 30%, var(--surface)); color: color-mix(in srgb, var(--c) 70%, var(--fg)); box-shadow: 0 0 0 2px var(--surface);
	}
	.cut { width: 28px; height: 28px; margin-top: 1px; display: grid; place-items: center; border-radius: var(--r-sm); color: var(--dim-3); }
	@media (hover: hover) { .cut:hover { background: var(--debit-container); color: var(--debit); } }
	.pick { padding: 10px 0 6px; display: grid; gap: 8px; }

	.sums { display: grid; gap: 5px; }
	.sum { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 12px; align-items: baseline; color: var(--dim-1); }
	.arrange .sum { grid-template-columns: minmax(0, 1fr) auto 28px; align-items: center; }
	.sum .v { font-family: var(--mono); font-variant-numeric: tabular-nums; font-size: 0.93em; text-align: right; color: var(--fg); display: inline-flex; align-items: baseline; justify-content: flex-end; gap: 8px; }
	.sum small { margin-left: 8px; font-size: 12px; color: var(--dim-3); }
	.good, .sum .v.good { color: var(--credit); }
	.sum b { font-size: 0.93em; }
	.grand { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; font-size: 16px; font-weight: 750; }
	.grand b { font-size: 24px; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; min-width: 0; }
	.grand b :global(.num) { font-family: var(--sans); letter-spacing: -0.02em; }
	.compact .grand b { font-size: 19px; }
	.foot { display: flex; flex-wrap: wrap; gap: 6px 18px; font-size: 13px; color: var(--dim-1); }
	.foot .good :global(svg) { color: inherit; }
	.check { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 7px; font-size: 13px; font-weight: 600; color: var(--credit); }
	.check > span:first-of-type { flex: 1 1 12em; }
	.check.bad { padding: 9px 11px; border-radius: var(--r-md); background: color-mix(in srgb, var(--pending) 12%, transparent); color: var(--pending); }
	.fixes { flex-basis: 100%; display: flex; flex-wrap: wrap; gap: 6px; }
	.notes { margin: 0; padding-left: 18px; font-size: 12.5px; color: var(--dim-2); }
	.none { margin: 4px 0; font-size: 13px; color: var(--dim-2); display: flex; align-items: center; gap: 6px; }
	.link { display: inline-flex; align-items: center; gap: 5px; min-height: 32px; padding: 0 10px; border-radius: var(--r-sm); background: var(--chip); color: var(--fg); font-family: var(--sans); font-size: 13px; font-weight: 650; }
	@media (hover: hover) { .link:hover { background: var(--chip-hover); } }
	.link.sm { min-height: 26px; padding: 0 8px; font-size: 12px; }
	.link.more, .link.addrow { justify-self: start; }
	.adds { display: flex; gap: 6px; }
	.add { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px; padding: 10px; border-radius: var(--r-md); background: var(--raised); }
	.add label { display: grid; gap: 3px; font-size: 12px; font-weight: 600; color: var(--dim-2); min-width: 0; }
	.add .w { flex: 1 1 11em; }
	.add .n { flex: 0 1 6.5em; }
	.add .tick { flex-basis: 100%; display: flex; align-items: center; gap: 7px; font-size: 13px; color: var(--fg); min-height: 28px; }
	.add input:not([type='checkbox']) { width: 100%; min-width: 0; height: 36px; padding: 0 10px; border-radius: var(--r-sm); border: 1px solid var(--border-normal); background: var(--surface); font-size: 14px; }
	.add input:focus { border-color: var(--accent); }
	.add input[type='checkbox'] { accent-color: var(--accent); width: 16px; height: 16px; }
	.go { display: flex; gap: 6px; }
	.err { flex-basis: 100%; margin: 0; font-size: 12.5px; font-weight: 600; color: var(--debit); }

	.split { display: grid; gap: 2px; }
	.person { display: grid; grid-template-columns: minmax(0, 1fr) auto auto auto; align-items: center; gap: 10px; min-height: 36px; font-size: 13.5px; }
	.pname { display: inline-flex; align-items: center; gap: 9px; justify-self: start; min-height: 36px; padding-right: 8px; border-radius: var(--r-pill); font-weight: 600; min-width: 0; overflow-wrap: anywhere; text-align: left; }
	.pname i { width: 24px; height: 24px; font-size: 10.5px; flex: none; }
	.person.on .pname { color: var(--accent-text); }
	.paid { display: inline-flex; align-items: center; gap: 4px; color: var(--credit); font-size: 12.5px; font-weight: 600; }
	.owes { font-size: 12.5px; color: var(--dim-2); }

	/* Narrow paper (a phone, a peek): two columns, the rest goes under the name. */
	@container (max-width: 460px) {
		.row, .gst .row { grid-template-columns: minmax(0, 1fr) auto; }
		.arrange .row, .arrange.gst .row { grid-template-columns: minmax(0, 1fr) auto 28px; }
		.row > .q, .row > .r, .row > .g { display: none; }
		.under { display: block; }
		/* In a payment the paper is short: the name, what it cost, one line of facts. */
		.compact .row.head { display: none; }
		.compact:not(.arrange) .item { padding: 2px 0; }
	}
	/* Short, with every detail: name over quantity and rate, set close, both beside the picture. */
	.compact:not(.arrange) .d { align-items: center; }
	.compact:not(.arrange) .nm { gap: 0; padding-top: 0; line-height: 1.3; }
	.compact:not(.arrange) .sub { gap: 0 10px; line-height: 1.3; }
	@media (pointer: coarse) {
		.link { position: relative; min-height: 32px; }
		.link::after { content: ''; position: absolute; inset: -6px 0; }
		.arrange .nm { gap: 3px; }
		.arrange .under { margin-top: 10px; padding-bottom: 8px; } /* a finger hits the name or the price, not both */
		.cut { width: 36px; height: 36px; margin: -3px -8px 0 0; }
	}
	@media (prefers-reduced-motion: reduce) { .item { transition: none; } }
	.more { display: flex; justify-content: space-between; align-items: center; gap: 12px; width: 100%; min-height: 40px; color: var(--dim-1); font-size: 14px; text-align: left; }
	.more .v { font-family: var(--mono); font-variant-numeric: tabular-nums; }
	.more span:first-child { display: inline-flex; align-items: center; gap: 4px; }
	@media (pointer: coarse) { .more { min-height: 44px; } }
</style>
