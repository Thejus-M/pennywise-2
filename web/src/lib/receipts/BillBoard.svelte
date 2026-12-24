<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	// The bill as the payment's main view: every item with the category of my
	// part, and (eye button) who shares it. People sit as badges on top; tap a
	// name, then tap the items they had. Saving sends it all at once
	// (bill.assign): tax, fees and discounts spread over the items on the
	// server, so the parts always add up to the payment. The amounts on the
	// badges come from the server after saving, never worked out here.
	import { store, M } from '#lib/store.svelte.ts';
	import { slipLines } from './bill-lines.ts';
	import CategoryPicker from '#lib/sections/CategoryPicker.svelte';
	import ItemThumb from '#lib/ui/ItemThumb.svelte';
	import { personInitials, splitColor } from '#lib/split/maths.ts';
	import { whoHad } from '#lib/split/state.ts';
	import * as S from '#lib/split/state.ts';
	import { billExtras } from '#lib/split/share.ts';
	import ItemSplit from './ItemSplit.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import ClubBrace from './ClubBrace.svelte';
	import CheckDraw from '#lib/ui/CheckDraw.svelte';
	import { buzz, popIn, glide } from '#lib/motion.ts';
	import { slide } from 'svelte/transition';
	import { untrack } from 'svelte';
	import { lineShares } from '#lib/split/maths.ts';

	type Pick = { category: string; subcategory: string; people: string[]; me: boolean };

	let {
		receipt,
		txn = null,
		open = '',
		readonly = false,
		onmark,
		startUnlocked = false,
		onexpand,
		active = $bindable(null),
		unsaved = $bindable(false),
		aside
	}: { onexpand?: () => void; receipt: any; txn?: any; open?: string; readonly?: boolean; onmark?: (who: string, settled: boolean) => void; startUnlocked?: boolean; active?: string | null; unsaved?: boolean; aside?: import('svelte').Snippet } = $props();

	const items = $derived<any[]>(receipt.items ?? []);
	const s = $derived(slipLines(receipt));
	// A bill linked to money paid out, or one still waiting for its payment
	// (the picks wait on the bill and go onto the payment when it comes).
	const waiting = $derived(!txn && receipt.state === 'unmatched' && items.length > 0);
	// `readonly`: the bill only shows; the people are on the avatar fan above and a tap there only highlights.
	// Nothing can change until Edit is pressed: opening a bill only shows it.
	const canEdit = $derived((!!txn && txn.amount < 0 && receipt.state === 'linked') || waiting);
	let unlocked = $state(untrack(() => startUnlocked));
	const editable = $derived(canEdit && unlocked);
	const split = $derived<any>(txn?.split ?? null);

	// Split in the splitter (or brought with its items): that says who had what, not the bill's picks.
	const exact = $derived(!!split?.detail && !split.detail.derived);

	function fromSaved(): Record<number, Pick> {
		const out: Record<number, Pick> = {};
		for (const it of receipt.items ?? []) {
			// No longer split: the people once picked on the bill are history.
			const a = receipt.assign?.[it.line];
			const had = exact ? whoHad(split.detail, it.line) : null;
			if (!receipt.assignFresh && (exact || (txn && !split))) {
				const c = a ?? it;
				out[it.line] = { category: c.category ?? '', subcategory: c.subcategory ?? '', people: (had ?? []).filter((n) => n !== 'You'), me: !had?.length || had.includes('You') };
				continue;
			}
			out[it.line] = a
				? { category: a.category ?? '', subcategory: a.subcategory ?? '', people: [...(a.people ?? [])], me: a.me !== false }
				: { category: it.category ?? '', subcategory: it.subcategory ?? '', people: [], me: true };
		}
		return out;
	}
	const savedKey = $derived(JSON.stringify([receipt.id, receipt.assign ?? null, exact ? split.detail : !split, items.map((i) => [i.line, i.category, i.subcategory])]));
	let draft = $state<Record<number, Pick>>({});
	let extra = $state<string[]>([]);
	$effect(() => {
		void savedKey;
		draft = fromSaved();
		extra = [];
	});
	const dirty = $derived(JSON.stringify(draft) !== JSON.stringify(fromSaved()));

	$effect(() => {
		unsaved = editable && (dirty || splitDirty);
		return () => (unsaved = false);
	});

	// Everyone on the bill: the ones picked, the ones on the payment's split, the ones just added.
	const names = $derived.by(() => {
		const seen: string[] = [];
		const add = (n: string) => n && !seen.some((x) => x.toLowerCase() === n.toLowerCase()) && seen.push(n);
		for (const it of items) for (const n of draft[it.line]?.people ?? []) add(n);
		for (const p of split?.people ?? []) add(p.person);
		for (const n of extra) add(n);
		return seen;
	});
	const order = $derived(['You', ...names]);
	const anyone = $derived(names.length > 0);
	let eye = $state(true);
	// Hide or show the category and the split on the bill (kept on this device).
	let showSplit = $state(typeof localStorage === 'undefined' ? true : localStorage.getItem('pw.billEye') !== '0');
	function toggleSplit() {
		showSplit = !showSplit;
		try { localStorage.setItem('pw.billEye', showSplit ? '1' : '0'); } catch {}
		buzz('tap');
	}
	let picking = $state<number | null>(null);
	let adding = $state(false);
	let newName = $state('');
	let saving = $state(false);

	const rs = (n: number) => '₹' + M.formatGrouped(Math.abs(Number(n) || 0));
	const on = (line: number, who: string) => (who === 'You' ? draft[line]?.me !== false : (draft[line]?.people ?? []).includes(who));
	const whoOn = (line: number) => order.filter((n) => on(line, n));
	const countOf = (who: string) => items.filter((it) => Number(it.amount) > 0 && on(it.line, who)).length;
	// Saved amounts, from the server: the payment's split.
	function savedTotal(who: string): number | null {
		if (dirty || splitDirty) return null;
		if (who === 'You') return split ? split.myShare : txn ? Math.abs(txn.amount) : null;
		return (split?.people ?? []).find((p: any) => p.person === who)?.share ?? null;
	}
	const settled = (who: string) => !!(split?.people ?? []).find((p: any) => p.person === who)?.settled;
	const catText = (p: Pick | undefined) =>
		p?.category
			? p.category + (p.subcategory ? ' › ' + p.subcategory : '')
			: txn?.category
				? txn.category + (txn.subcategory ? ' › ' + txn.subcategory : '')
				: receipt.category?.category
					? receipt.category.category + (receipt.category.subcategory ? ' › ' + receipt.category.subcategory : '')
					: 'Category';

	function tapItem(line: number) {
		if (!editable || !eye || !active) return;
		const p = draft[line];
		if (!p) return;
		if (active === 'You') p.me = !p.me;
		else p.people = p.people.includes(active) ? p.people.filter((n) => n !== active) : [...p.people, active];
		buzz('tap');
	}
	function pickCat(line: number, cat: string, sub: string) {
		const p = draft[line];
		if (p) {
			p.category = cat;
			p.subcategory = sub;
		}
		picking = null;
		buzz('tap');
	}
	function addPerson() {
		const n = newName.trim().replace(/\s+/g, ' ');
		newName = '';
		adding = false;
		if (!n) return;
		if (/^(you|me)$/i.test(n)) {
			store.toast('“You” is you already. Use another name.', 'debit');
			return;
		}
		const have = names.find((x) => x.toLowerCase() === n.toLowerCase());
		if (!have) extra = [...extra, n];
		active = have ?? n;
		buzz('tap');
	}
	function dropPerson(who: string) {
		for (const it of items) {
			const p = draft[it.line];
			if (p) p.people = p.people.filter((n) => n !== who);
		}
		extra = extra.filter((n) => n !== who);
		active = null;
	}
	// A line with a price that nobody is on.
	const orphan = $derived(items.find((it) => Number(it.amount) > 0 && !draft[it.line]?.me && !(draft[it.line]?.people ?? []).length) ?? null);
	async function save() {
		if (orphan) {
			store.toast(`Nobody is on ${orphan.description || 'an item'}. Tap a name, then the item.`, 'debit');
			return;
		}
		saving = true;
		const picks = items.map((it) => ({ line: it.line, ...draft[it.line] }));
		try {
			await store.assignReceipt(receipt.id, picks);
			buzz('success');
			active = null;
			unlocked = false;
		} finally {
			saving = false;
		}
	}
	const known = $derived<string[]>((store.people ?? []).map((p: any) => p.name).filter((n: string) => !names.includes(n)));
	// The people you split with most, to tap instead of typing.
	const quick = $derived(
		[...(store.people ?? [])]
			.sort((x: any, y: any) => (y.count ?? 0) - (x.count ?? 0) || String(y.lastDate ?? '').localeCompare(String(x.lastDate ?? '')))
			.map((p: any) => p.name as string)
			.filter((n: string) => !names.includes(n))
			.slice(0, 8)
	);
	// Nobody on the bill yet: one clear button starts the split.
	function startSplit() {
		adding = true;
		buzz('tap');
	}
	function addKnown(n: string) {
		newName = n;
		addPerson();
	}
	// Put the chosen person on every item with a price, or take them off all.
	const onAll = $derived(!!active && items.filter((it) => Number(it.amount) > 0).every((it) => on(it.line, active!)));
	function allItems() {
		if (!active) return;
		const put = !onAll;
		for (const it of items) {
			if (!(Number(it.amount) > 0)) continue;
			const p = draft[it.line];
			if (!p) continue;
			if (active === 'You') p.me = put;
			else if (put && !p.people.includes(active)) p.people = [...p.people, active];
			else if (!put) p.people = p.people.filter((n) => n !== active);
		}
		buzz('tap');
	}

	// ---- the split, inside the bill ----------------------------------------
	// Tap an item to open its split (who, and how: even, percent, shares, amount).
	// Clubs (items split as one) are drawn together under a curly brace. Nothing
	// is saved until the Save bar at the bottom.
	const paid = $derived(txn ? Math.abs(Number(txn.amount)) : 0);
	const splitOn = $derived(unlocked && !!txn && txn.amount < 0 && receipt.state === 'linked' && items.length > 0);
	const lines = $derived(S.billLines(receipt, paid));
	const detail0 = $derived<any>(split ? (S.itemDetail(split.detail, split.people, receipt.assign ?? null, lines, paid) ?? split.detail ?? null) : null);
	let sd = $state<S.Draft | null>(null);
	let sdBase = '';
	let openKey = $state<number | string | null>(null);
	let splitSaving = $state(false);
	let selecting = $state<number[]>([]);
	// Clubs are folded by default (one line: 'A + B', '330 + 650 = 980'); unfold to see each item and the brace.
	let unfolded = $state<string[]>([]);
	const toggleClub = (id: string) => {
		unfolded = unfolded.includes(id) ? unfolded.filter((x) => x !== id) : [...unfolded, id];
		buzz('tap');
	};
	let ch = $state<Record<string, number>>({});
	function ensure(): S.Draft {
		if (!sd) {
			sd = S.load(split ? { ...split, detail: detail0 } : null, lines);
			sdBase = JSON.stringify(sd);
		}
		return sd;
	}
	// A new bill resets everything; a refresh of the same bill never throws away what is being typed.
	let lastId = '';
	$effect(() => {
		const id = receipt.id;
		void JSON.stringify(split ?? null);
		untrack(() => {
			if (id !== lastId) {
				sd = null;
				openKey = null;
				selecting = [];
				unlocked = startUnlocked;
			} else if (!splitDirty) {
				sd = null;
			}
			lastId = id;
		});
	});
	const dd = $derived<S.Draft | null>(sd ?? (split ? S.load({ ...split, detail: detail0 }, lines) : null));
	const splitDirty = $derived(!!sd && JSON.stringify(sd) !== sdBase);
	const check = $derived(sd ? S.work(sd, lines, paid) : null);
	const clubs = $derived<S.Club[]>(dd?.clubs ?? []);
	const clubOfLine = $derived(new Map(clubs.flatMap((c) => c.lines.map((l) => [l, c] as const))));
	const groups = $derived.by(() => {
		const out: any[] = [];
		const done = new Set<string>();
		for (const it of items) {
			const c = clubOfLine.get(it.line);
			if (!c) {
				out.push({ k: 'item', it });
				continue;
			}
			if (done.has(c.id)) continue;
			done.add(c.id);
			const its = items.filter((x) => c.lines.includes(x.line));
			out.push({ k: 'club', c, its, amount: its.reduce((a, x) => a + (Number(x.amount) || 0), 0) });
		}
		return out;
	});
	const whoFor = (line: number | string): string[] => (dd ? (S.whoHad(dd, line as number) ?? ['You']) : whoOn(line as number));
	const lit = (line: number | string) => !!active && (dd ? whoFor(line).includes(active) : on(line as number, active));
	function rowClick(line: number, e?: MouseEvent) {
		if (e?.shiftKey && splitOn && !clubOfLine.has(line)) {
			selecting = selecting.includes(line) ? selecting.filter((x) => x !== line) : [...selecting, line];
			return;
		}
		if (selecting.length) {
			selecting = selecting.includes(line) ? selecting.filter((x) => x !== line) : [...selecting, line];
			buzz('tap');
			return;
		}
		if (editable && eye && active && !split) return tapItem(line);
		if (!splitOn) return;
		ensure();
		openKey = openKey === line ? null : line;
		buzz('tap');
	}
	// Long press (touch) or Shift-click (mouse) starts picking items to club.
	let pressT: ReturnType<typeof setTimeout> | undefined;
	function rowDown(e: PointerEvent, line: number) {
		if (!splitOn || clubOfLine.has(line)) return;
		if (e.pointerType === 'mouse') return;
		clearTimeout(pressT);
		pressT = setTimeout(() => {
			if (!selecting.includes(line)) selecting = [...selecting, line];
			buzz('success');
		}, 450);
	}
	const rowUp = () => clearTimeout(pressT);
	function makeClub() {
		if (selecting.length < 2) return;
		sd = S.club(ensure(), lines, selecting, '');
		selecting = [];
		buzz('success');
	}
	function unclub(id: string) {
		if (!sd) return;
		sd = S.unclub(sd, lines, id);
		openKey = null;
	}
	function cancelEdit() {
		unlocked = false;
		sd = null;
		openKey = null;
		selecting = [];
		active = null;
		adding = false;
		draft = fromSaved();
		extra = [];
	}
	async function saveSplit() {
		if (!sd || !txn) return;
		const p = S.savePayload(sd, lines, paid);
		if (!p) {
			store.toast('This split does not add up yet. Check the amounts.', 'debit');
			return;
		}
		splitSaving = true;
		try {
			if ('unsplit' in p) await store.unsplitTxn(txn.id);
			else await store.splitTxn(txn.id, p.people, p.detail);
			buzz('success');
			sd = null;
			openKey = null;
			unlocked = false;
		} finally {
			splitSaving = false;
		}
	}
	// Common rows (GST, charges, discount): everyone who has an item pays the same part.
	const xs = $derived(billExtras(receipt));
	const youOut = $derived(!!dd && dd.people.length > 0 && S.work(dd, lines, paid).youOut === true);
	const order2 = $derived(dd ? (youOut ? [...dd.people] : ['You', ...dd.people]) : []);
	const bds = $derived<Record<string, any> | null>(dd && dd.people.length ? Object.fromEntries(order2.map((n) => [n, S.breakdown(dd, lines, paid, n, xs)])) : null);
	const sharers = $derived(bds ? order2.filter((n) => (bds[n].extraEach ?? 0) !== 0) : []);
	const extraPart = (n: string, label: string): number | null => bds?.[n]?.extras?.find((x: any) => x.label === label)?.amount ?? null;
	const partsSum = $derived(bds ? order2.reduce((a, n) => a + bds[n].total, 0) : 0);
	// Who has an item and how much of it: the saved split, else the bill's picks (even).
	function shares(line: number | string, amount: number): { name: string; amount: number }[] {
		if (dd) {
			const ls = lineShares(dd, line as number, amount) as { name: string; amount: number }[];
			if (ls.length) return ls;
		}
		const who = dd ? whoFor(line) : whoOn(line as number);
		return who.length ? who.map((n) => ({ name: n, amount: amount / who.length })) : [];
	}
	function linePart(line: number | string, amount: number): number | null {
		if (!dd || !active) return null;
		const ls = lineShares(dd, line as number, amount) as { name: string; amount: number }[];
		return ls.find((x) => x.name === active)?.amount ?? null;
	}
	const me = $derived(active && bds ? (bds[active] ?? null) : null);
	const mePct = $derived(me && paid > 0 ? Math.round((me.total / paid) * 1000) / 10 : 0);
	const meSplit = $derived(active && active !== 'You' ? (split?.people ?? []).find((p: any) => p.person === active) : null);
	// Split all: Equal all, or one percentage per person for the whole bill.
	let allMode = $state<'equal' | 'percent'>('equal');
	$effect(() => {
		if (sd) allMode = S.isEqualAll(sd) ? 'equal' : Object.keys(sd.overrides).length && sd.items.every((t) => t.mode === 'even') ? 'percent' : allMode;
	});
	const pcts = $derived(sd ? S.billPercents(sd, lines, paid) : {});
	const pctSum = $derived(Math.round(Object.values(pcts).reduce((a, v) => a + v, 0) * 10) / 10);
	const custom = $derived(!!sd && sd.items.some((t) => t.mode !== 'even'));
	/** Waits for an answer: this choice replaces the splits of single items. */
	let askAll = $state<'' | 'equal' | 'percent'>('');
	function chooseAll(m: 'equal' | 'percent', sure = false) {
		const d = ensure();
		if (m === allMode && !(m === 'equal' && !S.isEqualAll(d))) return;
		if (custom && !sure) return void (askAll = m);
		askAll = '';
		allMode = m;
		if (m === 'equal') sd = S.setEqualAll(d);
		else {
			// keep the exact amounts (no rounding from the shown percentages)
			const base = S.setEqualAll(d);
			const r = S.work(d, lines, paid);
			sd = { ...base, overrides: Object.fromEntries(base.people.map((n) => [n, r.shares[n] ?? 0])) };
		}
		buzz('tap');
	}
	function setPct(n: string, v: number) {
		const d = ensure();
		const next = { ...S.billPercents(d, lines, paid), [n]: Math.max(0, Math.min(100, v)) };
		const others = d.people.reduce((a, p) => a + (next[p] ?? 0), 0);
		sd = S.setBillPercent(S.setEqualAll(d), paid, { ...next, You: Math.max(0, 100 - others) });
	}
	// Who carries a tax, charge, discount or round-off row: equal among the people who share an item
	// when it is a real extra; split by what each person's items cost when the tax is in the prices.
	function rowParts(l: { label: string; amount: number | string | null }): { name: string; amount: number }[] {
		if (!bds) return [];
		const amt = Math.abs(Number(l.amount) || 0);
		if (!amt) return [];
		const byItems = s.taxIncluded || !sharers.length || (dd?.extras?.mode === 'percent');
		const weights = Object.fromEntries(
			order2.map((n) => [n, byItems ? bds[n].lines.reduce((a: number, x: any) => a + x.amount, 0) : sharers.includes(n) ? 1 : 0])
		);
		const got = S.apportion(amt, weights);
		return order2.map((n) => ({ name: n, amount: got[n] })).filter((w) => w.amount > 0);
	}
	const knownPeople = $derived<string[]>((store.people ?? []).map((p: any) => p.name));
	const clubName = (c: S.Club) => c.name || 'Together';
	const listId = `bb-${Math.random().toString(36).slice(2, 8)}`;
</script>

{#snippet splitRow(parts: { name: string; amount: number }[])}
	{@const tot = parts.reduce((a, w) => a + w.amount, 0)}
	{#if parts.length && tot > 0 && parts.some((w) => w.name !== 'You')}
		{@const pc = (v: number) => Math.round((v / tot) * 1000) / 10}
		{@const mine = active ? parts.find((w) => w.name === active) : null}
		<span class="split">
			<span class="who">{#each parts as w (w.name)}<i class="pc" class:fade={!!active && active !== w.name} style="background:{splitColor(w.name, order)}" title="{w.name} {rs(w.amount)}">{w.name === 'You' ? 'Y' : personInitials(w.name)}</i>{/each}</span>
			<span class="mbar" aria-hidden="true">{#each parts as w (w.name)}<span style="flex:{Math.max(w.amount, 0.01)};background:{splitColor(w.name, order)}" class:fade={!!active && active !== w.name}></span>{/each}</span>
			<span class="pct num" style={mine ? `color:${splitColor(mine.name, order)}` : ''}>{mine ? pc(mine.amount) + '%' : active ? '' : parts.length === 1 ? '100%' : (parts.every((w) => Math.abs(pc(w.amount) - pc(parts[0].amount)) < 0.2) ? pc(parts[0].amount) + '% each' : parts.map((w) => pc(w.amount)).join('/') + '%')}</span>
		</span>
	{/if}
{/snippet}

{#snippet itemRow(it: any)}
	{@const p = draft[it.line]}
	{@const q = Number(it.qty) || 1}
	{@const has = lit(it.line)}
	{@const price = Number(it.rate) || Number(it.amount) / q}
	{@const priced = Number(it.amount) > 0}
	{@const pickable = (editable && eye && !!active) || (splitOn && priced)}
	{@const catName = p?.category || txn?.category || receipt.category?.category || ''}
	{@const catSub = p?.category ? p?.subcategory : (txn?.category ? txn?.subcategory : receipt.category?.subcategory) || ''}
	{@const parts = priced ? shares(it.line, Number(it.amount)) : []}
	<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
	<div class="item row5" class:tappable={pickable} class:has class:off={!!active && !has} class:selected={selecting.includes(it.line)}
		role={pickable ? 'button' : undefined} tabindex={pickable ? 0 : undefined}
		aria-pressed={editable && eye && active ? has : undefined}
		aria-expanded={splitOn && !selecting.length ? openKey === it.line : undefined}
		onpointerdown={(e) => rowDown(e, it.line)} onpointerup={rowUp} onpointerleave={rowUp} onpointercancel={rowUp}
		onclick={(e) => rowClick(it.line, e)} onkeydown={(e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); rowClick(it.line); } }}>
		<span class="d">
			{#if it.photo}<ItemThumb id={receipt.id} line={it.photoLine ?? it.line} size={32} />{/if}
			<span class="name">{it.description || it.name || 'Item'}</span>
			{#if priced && (showSplit || editable)}
				{#if p?.me !== false && editable}
					<button class="catbtn" aria-label="Category: {catName || 'none'}. Change" aria-expanded={picking === it.line}
						onclick={(e) => { e.stopPropagation(); picking = picking === it.line ? null : it.line; }}>
						<CatAvatar category={catName} sub={catSub} amount={-1} size={22} />
					</button>
				{:else}
					<span class="catmark"><CatAvatar category={catName} sub={catSub} amount={-1} size={22} /></span>
				{/if}
			{/if}
		</span>
		<span class="c q num">{Number.isInteger(q) ? q : Math.round(q * 1000) / 1000}</span>
		<span class="c num">{rs(price)}</span>
		<span class="a">{it.amount < 0 ? '-' : ''}{rs(it.amount)}</span>
		{#if priced && showSplit}<span class="under">{@render splitRow(parts)}</span>{/if}
	</div>
	{#if picking === it.line}
		<div class="picker" transition:slide={{ duration: 180 }}>
			<CategoryPicker amount={-1} current={p?.category ?? ''} onpick={(c, sub) => pickCat(it.line, c, sub)} />
		</div>
	{/if}
{/snippet}

<div class="board" class:eye>
	<div class="bar">
		<div class="ttl">
			<b>{receipt.merchant || 'Bill'}</b>
			<span class="dim3">{items.length} item{items.length === 1 ? '' : 's'}{receipt.date ? ' · ' + M.formatDate(receipt.date) : ''}</span>
		</div>
		{#if open}<a class="link" href={open}>Open</a>{/if}
		{@render aside?.()}
		{#if bds || anyone}
			<button class="eye-btn" aria-pressed={!showSplit} aria-label={showSplit ? 'Hide category and split' : 'Show category and split'} title={showSplit ? 'Hide category and split' : 'Show category and split'} onclick={toggleSplit}><Icon name={showSplit ? 'eye' : 'eyeoff'} size={18} /></button>
		{/if}
		{#if canEdit}
			{#if unlocked}
				<button class="edit-btn on" aria-label="Cancel editing" title="Cancel" onclick={cancelEdit}><Icon name="close" size={16} /><span class="lbl">Cancel</span></button>
			{:else}
				<button class="edit-btn" aria-label="Edit this bill" title="Edit" onclick={() => { if (onexpand) onexpand(); else { unlocked = true; buzz('tap'); } }}><Icon name="pencil" size={16} /><span class="lbl">Edit</span></button>
			{/if}
		{/if}
		{#if me && active}
			<p class="picked" style="--c: {splitColor(active, order)}"><i class="pc" style="background:{splitColor(active, order)}">{active === 'You' ? 'Y' : personInitials(active)}</i><b>{active === 'You' ? 'You' : active.split(' ')[0]}</b><span class="num">{rs(me.total)} · {mePct}% of {rs(paid)}</span></p>
		{/if}
		{#if readonly}
			<!-- the people are the cards above -->
		{:else if editable && !anyone}
			<button class="split-btn" onclick={startSplit}>
				<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="9" cy="8" r="3.2" /><path d="M3 19c.6-3.2 3-5 6-5s5.4 1.8 6 5" /><path d="M17 8v6M14 11h6" /></svg>
				Split with people
			</button>
		{/if}
	</div>

	{#if eye && (!readonly || unlocked)}
		<div class="people" transition:slide={{ duration: 180 }}>
			<div class="badges" role="group" aria-label="Who shares this bill">
				{#each order as who (who)}
					{@const tot = savedTotal(who)}
					<button class="badge" class:active={active === who} class:dim={!!active && active !== who} style="--c: {splitColor(who, order)}" aria-pressed={active === who}
						disabled={!editable} in:popIn={{ duration: 180 }}
						onclick={() => { active = active === who ? null : who; buzz('tap'); }}>
						<span class="ini">{who === 'You' ? 'Y' : personInitials(who)}</span>
						<span class="nm">{who}</span>
						<span class="amt">{tot != null ? rs(tot) : `${countOf(who)} item${countOf(who) === 1 ? '' : 's'}`}{#if who !== 'You' && settled(who)} ✓{/if}</span>
					</button>
				{/each}
				{#if editable}
					{#if adding}
						<!-- svelte-ignore a11y_autofocus -->
						<input class="add-in" bind:value={newName} list={listId} placeholder="Name" maxlength="60" autofocus
							onkeydown={(e) => { if (e.key === 'Enter') addPerson(); if (e.key === 'Escape') { adding = false; newName = ''; } }}
							onblur={() => { if (newName.trim()) addPerson(); }} />
						<datalist id={listId}>{#each known as n (n)}<option value={n}></option>{/each}</datalist>
						{#each quick as n (n)}
							<button class="badge add known" onpointerdown={(e) => e.preventDefault()} onmousedown={(e) => e.preventDefault()} onclick={() => addKnown(n)}>+ {n}</button>
						{/each}
						<button class="badge add" onpointerdown={(e) => e.preventDefault()} onclick={() => { adding = false; newName = ''; }}>Cancel</button>
					{:else}
						<button class="badge add" onclick={() => (adding = true)}>+ Add</button>
					{/if}
				{/if}
			</div>
			{#if editable}
				<p class="hint">
					{#if active}
						Tap the items {active === 'You' ? 'you' : active} had.
						<button class="link" onclick={allItems}>{onAll ? 'None' : 'All items'}</button>
						{#if active !== 'You'}<button class="link" onclick={() => active && dropPerson(active)}>Take {active} off the bill</button>{/if}
						<button class="link" onclick={() => (active = null)}>Done</button>
					{:else if adding}
						Type a name, or tap someone you split with before.
					{:else}
						Tap a name, then tap the items they had. Tax and charges are shared the same way.
					{/if}
				</p>
			{/if}
			{#if waiting && receipt.assignPending && !dirty}
				<p class="hint dim3">Saved. It goes onto the payment when it comes from the bank.</p>
			{/if}
			{#if split && editable && (exact || Object.keys(receipt.assign ?? {}).length === 0)}
				<p class="hint dim3">{exact ? 'A change here shares tax by item price, so the amounts can change a little. To keep control of each amount, use Edit split.' : 'This payment is split by amount. Assigning items replaces that split.'}</p>
			{/if}
		</div>
	{/if}

	{#if splitOn && dd && dd.people.length}
		<div class="whole" role="group" aria-label="Split the whole bill">
			<div class="modes" role="radiogroup" aria-label="Split all" use:glide={{ active: 'button.on', bg: 'var(--accent-container)', radius: 'var(--r-md)' }}>
				<button role="radio" aria-checked={allMode === 'equal'} class:on={allMode === 'equal'} title="Equal all" onclick={() => chooseAll('equal')}><Icon name="equals" size={16} /> Equal all</button>
				<button role="radio" aria-checked={allMode === 'percent'} class:on={allMode === 'percent'} title="Percentage" onclick={() => chooseAll('percent')}><Icon name="percent" size={16} /> Percentage</button>
			</div>
			{#if askAll}
				<div class="askall" role="group" aria-label="Replace the splits of single items?">
					<span>Some items have their own split. Replace them?</span>
					<Button small first kind="quiet" onclick={() => (askAll = '')}>Keep them</Button>
					<Button small kind="tonal" onclick={() => askAll && chooseAll(askAll, true)}>Replace</Button>
				</div>
			{/if}
			<div class="xmode" role="group" aria-label="Split the tax and charges">
				<span class="dim2">Tax and charges</span>
				<button class:on={(sd ?? dd)?.extras?.mode !== 'percent'} aria-pressed={(sd ?? dd)?.extras?.mode !== 'percent'} onclick={() => { sd = S.setExtras(ensure(), 'equal'); buzz('tap'); }}><Icon name="equals" size={14} /> Equal</button>
				<button class:on={(sd ?? dd)?.extras?.mode === 'percent'} aria-pressed={(sd ?? dd)?.extras?.mode === 'percent'} title="Each person pays the tax in the same share as their items" onclick={() => { sd = S.setExtras(ensure(), 'percent'); buzz('tap'); }}><Icon name="percent" size={14} /> By percentage</button>
			</div>
			<label class="incl"><input type="checkbox" checked={S.includesMe(sd ?? dd!)} disabled={!(sd ?? dd)?.people.length} onchange={(e) => { const d = ensure(); sd = S.setIncludeMe(d, e.currentTarget.checked); buzz('tap'); }} /> <span>Include me in this split</span></label>
			{#if allMode === 'percent' && sd}
				<ul class="pcts">
					{#each ['You', ...sd.people] as n (n)}
						<li><i class="pc" style="background:{splitColor(n, order)}">{n === 'You' ? 'Y' : personInitials(n)}</i><span class="nm">{n}</span>
							<label class="val"><input inputmode="decimal" disabled={n === 'You'} value={pcts[n] ?? 0} aria-label="{n} percent" onchange={(e) => setPct(n, Number(e.currentTarget.value))} /><span>%</span></label>
							<span class="num got">{rs(n === 'You' ? check?.mine ?? 0 : check?.shares?.[n] ?? 0)}</span></li>
					{/each}
				</ul>
				<p class="live" class:off={Math.abs(pctSum - 100) >= 0.2}>{pctSum}% of 100%{Math.abs(pctSum - 100) < 0.2 ? ' ✓' : ''}. You keep what the others do not take.</p>
			{:else}
				<p class="live">Every item is shared evenly by the people on it. Tap an item to change one.</p>
			{/if}
		</div>
	{/if}

	<div class="slip">
		<div class="item row5 head" aria-hidden="true"><span class="d">Item</span><span class="c q">Qty</span><span class="c">Price</span><span class="a">Amount</span></div>
		{#each groups as g (g.k === 'item' ? g.it.line : g.c.id)}
			{#if g.k === 'item'}
				{@render itemRow(g.it)}
				{#if openKey === g.it.line && sd}
					<ItemSplit bind:draft={sd} rowKey={g.it.line} amount={Number(g.it.amount)} title={g.it.description || 'Item'} known={knownPeople} />
				{/if}
			{:else}
				{@const c = g.c}
				{#if !unfolded.includes(c.id)}
					{@const cp = showSplit ? shares(c.id, g.amount) : []}
					<button class="cfold" class:off={!!active && !!dd && !whoFor(c.id).includes(active)} aria-expanded="false"
						aria-label="{g.its.length} items together, {rs(g.amount)}. Unfold" onclick={() => toggleClub(c.id)}>
						<span class="cn"><span class="cname">{g.its.map((x: any) => x.description || x.name || 'Item').join(' + ')}</span><span class="chev" aria-hidden="true"><Icon name="down" size={16} /></span></span>
						<span class="cq num">{#each g.its as x (x.line)}<span class="ln">{Number(x.qty) || 1}</span>{/each}</span>
						<span class="cp num">{#each g.its as x (x.line)}<span class="ln">{rs(Number(x.rate) || Number(x.amount) / (Number(x.qty) || 1))}</span>{/each}</span>
						<span class="ca num">{rs(g.amount)}</span>
						<span class="ceq num">{g.its.map((x: any) => rs(x.amount)).join(' + ')} = {rs(g.amount)}</span>
						{#if cp.length}<span class="under">{@render splitRow(cp)}</span>{/if}
					</button>
				{:else}
				<button class="cfoldbtn" aria-expanded="true" onclick={() => toggleClub(c.id)}><Icon name="up" size={14} /> Fold {g.its.length} items</button>
				<div class="club" class:open={openKey === c.id}>
					<div class="members" bind:clientHeight={ch[c.id]}>
						{#each g.its as it (it.line)}{@render itemRow(it)}{/each}
					</div>
					<span class="brace"><ClubBrace height={ch[c.id] ?? 80} /></span>
					<button class="club-chip" disabled={!splitOn} aria-expanded={openKey === c.id} aria-label="Split of {clubName(c)}: {g.its.length} items together"
						onclick={() => { if (!splitOn) return; ensure(); openKey = openKey === c.id ? null : c.id; buzz('tap'); }}>
						<b>{clubName(c)}</b>
						<span class="num">{rs(g.amount)}</span>
						<span class="who">{#each whoFor(c.id) as w (w)}<i class="pc" style="background:{splitColor(w, order)}" title={w}>{w === 'You' ? 'Y' : personInitials(w)}</i>{/each}</span>
					</button>
					{#if openKey === c.id && sd}
						<div class="club-panel">
							<ItemSplit bind:draft={sd} rowKey={c.id} amount={g.amount} title={clubName(c)} known={knownPeople} isClub onunclub={() => unclub(c.id)} />
						</div>
					{/if}
				</div>
				{/if}
			{/if}
		{/each}
		{#if s.lines.length}
			<div class="rule thin"></div>
			{#each s.lines as l, i (i)}
				{@const rp = showSplit ? rowParts(l) : []}
				<div class="item extra" class:off={!!active && rp.length > 0 && !rp.some((w) => w.name === active)}><span class="d">{l.label}</span><span class="a">{l.note === 'free' ? 'free' : (Number(l.amount) < 0 ? '-' : '') + rs(Number(l.amount))}</span>
					{#if rp.length}
						<span class="under">{@render splitRow(rp)}<span class="how dim3">{s.taxIncluded || !sharers.length ? 'in the prices, split by items' : 'shared equally'}</span></span>
					{/if}
				</div>
			{/each}
		{/if}
		<div class="rule"></div>
		{#if bds && sharers.length && !s.lines.length}
			<p class="shared dim3">Tax and charges are shared equally by the {sharers.length} people who have an item: {rs(bds[sharers[0]].extraEach)} each.</p>
		{:else if bds && sharers.length}
			<p class="shared dim3">Shared equally by the {sharers.length} people who have an item.</p>
		{/if}
		<div class="item total"><span class="d">Total</span><span class="a">{rs(s.printed ?? receipt.total)}</span></div>
		{#if me && active}
			<div class="person" style="--pct: {Math.min(100, mePct)}%; --c: {splitColor(active, order)}" aria-live="polite">
				<div class="prow"><span>Items</span><span class="num">{rs(me.lines.reduce((a: number, l: any) => a + l.amount, 0))}</span></div>
				{#each me.extras as x (x.label)}<div class="prow quiet"><span>{x.label}</span><span class="num">{rs(x.amount)}</span></div>{/each}
				{#if Math.abs(me.adjust) >= 0.01}<div class="prow quiet"><span>Rounding / typed total</span><span class="num">{rs(me.adjust)}</span></div>{/if}
				<div class="prow big"><span>{active === 'You' ? 'Your' : active.split(' ')[0] + "'s"} total</span><span class="num">{rs(me.total)} <span class="pct">{mePct}% of {rs(paid)}</span></span></div>
				{#if meSplit && onmark}
					<button class="link" onclick={() => onmark!(active!, !meSplit.settled)}><Icon name="checkcircle" size={16} /> {meSplit.settled ? 'Paid back · Undo' : 'Mark paid back'}</button>
				{/if}
			</div>
		{/if}
		{#if bds}
			<p class="shared" class:off={Math.abs(partsSum - paid) >= 0.015}>
				{#each order2 as n, i (n)}{i ? ' + ' : ''}<span class="num" class:dim={!!active && active !== n}>{n === 'You' ? 'You' : n.split(' ')[0]} {rs(bds[n].total)}</span>{/each}
				= <b class="num">{rs(partsSum)}</b>{#if Math.abs(partsSum - paid) < 0.015} <CheckDraw size={12} />{/if}
			</p>
		{/if}
		{#if txn && receipt.total != null && Math.abs(Math.abs(txn.amount) - Math.abs(Number(receipt.total))) >= 0.01}
			<p class="paid dim3">Paid {rs(txn.amount)}; the difference is shared like tax.</p>
		{/if}
	</div>

	{#if selecting.length}
		<div class="savebar" transition:slide={{ duration: 160 }}>
			<span class="dim2">{selecting.length} picked. Pick two or more items to split as one.</span>
			<Button onclick={() => (selecting = [])}>Cancel</Button>
			<Button kind="main" disabled={selecting.length < 2} onclick={makeClub}>Club</Button>
		</div>
	{:else if splitDirty}
		<div class="savebar" transition:slide={{ duration: 160 }}>
			<span class="dim2" class:warn={check && !check.ok}>{check && !check.ok ? 'Some item does not add up yet' : 'Split not saved yet'}</span>
			<Button label="Undo changes" title="Undo" onclick={() => { sd = null; openKey = null; }}><Icon name="undo" size={16} /><span class="lbl">Undo</span></Button>
			<Button kind="main" disabled={splitSaving || !check?.ok} onclick={saveSplit}>{#if splitSaving}Saving…{:else}<Icon name="check" size={16} /><span class="lbl">Save split</span>{/if}</Button>
		</div>
	{/if}

	{#if dirty && editable}
		<div class="savebar" transition:slide={{ duration: 160 }}>
			<span class="dim2">{orphan ? `Nobody is on ${orphan.description || 'an item'} yet` : 'Not saved yet'}</span>
			<Button onclick={() => { draft = fromSaved(); extra = []; active = null; }}>Undo</Button>
			<Button kind="main" disabled={saving || !!orphan} onclick={save}>{saving ? 'Saving…' : 'Save'}</Button>
		</div>
	{/if}
</div>

<style>
	.board {
		display: grid;
		gap: 8px;
		min-width: 0;
		max-width: 100%;
	}
	/* One row: title left, small people circles and Edit right. Never wraps. */
	.bar {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 4px 8px;
	}
	.bar > :global(.fan) {
		flex: none;
		max-width: 55%;
		margin-left: auto;
	}
	.picked {
		order: 9;
		flex: 1 1 100%;
		display: flex;
		align-items: center;
		gap: 6px;
		margin: 0;
		font-size: 12px;
		min-width: 0;
	}
	.picked .pc {
		margin: 0;
		width: 18px;
		height: 18px;
		font-size: 9px;
	}
	.picked .num {
		color: var(--dim-1);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.ttl {
		flex: 1;
		min-width: 0;
		display: grid;
	}
	.ttl b {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.ttl span {
		font-size: 12px;
	}
	.edit-btn {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-height: 44px;
		padding: 0 14px;
		border-radius: 999px;
		border: 1px solid var(--sep);
		background: none;
		color: var(--fg);
		font-size: 13px;
		font-weight: 650;
		transition: background-color var(--t-fast) linear, transform var(--t-fast) var(--ease-settle);
	}
	.edit-btn:active {
		transform: scale(0.95);
	}
	.edit-btn.on {
		background: var(--fill-selected, rgba(127, 127, 127, 0.15));
	}
	.split-btn {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		height: 34px;
		padding: 0 12px;
		border-radius: var(--r-pill);
		border: 1px solid color-mix(in srgb, var(--accent) 50%, transparent);
		background: color-mix(in srgb, var(--accent) 14%, transparent);
		color: var(--fg);
		font: inherit;
		font-size: 13px;
		font-weight: 600;
		cursor: pointer;
		transition: transform 0.12s;
	}
	.split-btn:active {
		transform: scale(0.95);
	}
	.split-btn svg {
		width: 18px;
		height: 18px;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linecap: round;
	}
	.people {
		display: grid;
		gap: 6px;
	}
	.badges {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.badge {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 3px 10px 3px 3px;
		border-radius: var(--r-lg);
		border: 1.5px solid color-mix(in srgb, var(--c) 55%, transparent);
		background: color-mix(in srgb, var(--c) 14%, transparent);
		color: var(--fg);
		font: inherit;
		font-size: 13px;
		cursor: pointer;
		transition: opacity 0.18s, transform 0.12s, box-shadow 0.18s;
	}
	.badge:disabled {
		cursor: default;
	}
	.badge:active:not(:disabled) {
		transform: scale(0.95);
	}
	.badge.active {
		box-shadow: 0 0 0 2px var(--c);
		background: color-mix(in srgb, var(--c) 28%, transparent);
	}
	.badge.dim {
		opacity: 0.5;
	}
	.badge .ini {
		display: inline-grid;
		place-items: center;
		width: 24px;
		height: 24px;
		border-radius: 50%;
		background: var(--c);
		color: #111;
		font-size: 11px;
		font-weight: 700;
	}
	.badge .nm {
		font-weight: 600;
		max-width: 9em;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.badge .amt {
		font-family: var(--mono);
		font-variant-numeric: tabular-nums;
		font-size: 12px;
		color: var(--dim-2);
	}
	.badge.add {
		--c: var(--dim-3, #888);
		padding: 6px 12px;
		border-style: dashed;
		background: none;
		color: var(--dim-2);
	}
	.badge.add.known {
		border-style: solid;
		color: var(--fg);
	}
	.add-in {
		width: 9em;
		padding: 6px 10px;
		border-radius: var(--r-lg);
		border: 1px solid var(--sep);
		background: var(--raised);
		color: inherit;
		font: inherit;
		font-size: 13px;
	}
	.hint {
		margin: 0;
		font-size: 12px;
		color: var(--dim-2);
		display: flex;
		flex-wrap: wrap;
		gap: 4px 10px;
		align-items: baseline;
	}
	.slip {
		position: relative;
		min-width: 0;
		container-type: inline-size;
		margin-top: 6px;
		padding: 14px 12px 10px;
		border-radius: 0 0 12px 12px;
		background: var(--raised);
		display: grid;
		gap: 2px;
		font-size: 13px;
		overflow-wrap: anywhere;
	}
	.slip::before {
		content: '';
		position: absolute;
		left: 0;
		right: 0;
		top: -5px;
		height: 10px;
		background: radial-gradient(circle at 5px 0, transparent 4px, var(--raised) 4.5px) 0 0 / 10px 10px repeat-x;
	}
	.item {
		display: grid;
		grid-template-columns: minmax(0, 1fr) auto;
		column-gap: 12px;
		row-gap: 3px;
		align-items: baseline;
		padding: 6px 6px;
		margin: 0 -6px;
		border-radius: var(--r-sm);
		transition: background 0.15s, opacity 0.15s;
	}
	.item.tappable {
		cursor: pointer;
	}
	.item.tappable:active {
		background: var(--fill-selected, rgba(127, 127, 127, 0.12));
	}
	.item.has {
		background: color-mix(in srgb, var(--accent) 10%, transparent);
	}
	.item.off {
		opacity: 0.55;
	}
	.item.extra {
		padding: 2px 6px;
		color: var(--dim-2);
	}
	.item.total {
		font-weight: 700;
		font-size: 14px;
	}
	.name {
		line-height: 1.35;
	}
	.a {
		font-family: var(--mono);
		font-variant-numeric: tabular-nums;
		text-align: right;
	}
	.under {
		grid-column: 1 / -1;
		display: flex;
		align-items: center;
		gap: 8px;
		min-height: 0;
	}
	.under:empty {
		display: none;
	}
	.who {
		margin-left: auto;
		display: inline-flex;
	}
	.pc {
		display: inline-grid;
		place-items: center;
		width: 20px;
		height: 20px;
		margin-left: -4px;
		border-radius: 50%;
		border: 1.5px solid var(--raised);
		color: #111;
		font-size: 10px;
		font-style: normal;
		font-weight: 700;
	}
	.picker {
		padding: 6px 0 10px;
	}
	.rule {
		border-top: 1px dashed var(--sep);
		margin: 6px 0;
	}
	.rule.thin {
		opacity: 0.6;
	}
	.paid {
		margin: 4px 0 0;
		font-size: 12px;
	}
	.savebar {
		position: sticky;
		bottom: 8px;
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 8px 10px;
		border-radius: var(--r-lg);
		background: var(--raised);
		box-shadow: 0 4px 18px rgba(0, 0, 0, 0.25);
	}
	.savebar span {
		flex: 1;
		font-size: 13px;
	}
	.club {
		display: grid;
		grid-template-columns: minmax(0, 1fr) 16px auto;
		column-gap: 6px;
		align-items: stretch;
		margin: 2px 0;
	}
	.club .members {
		min-width: 0;
	}
	.club .brace {
		align-self: start;
		color: var(--accent-text);
		opacity: 0.9;
		pointer-events: none;
	}
	.club-chip {
		align-self: center;
		display: grid;
		gap: 2px;
		justify-items: start;
		max-width: 7.5rem;
		min-height: 44px;
		padding: 6px 10px;
		border-radius: var(--r-md);
		background: color-mix(in srgb, var(--accent) 12%, transparent);
		color: var(--fg);
		font-size: 12px;
		text-align: left;
		transition: transform var(--t-fast) var(--ease-settle);
	}
	.club-chip:active {
		transform: scale(0.96);
	}
	.club-chip b {
		font-size: 12px;
		max-width: 100%;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.club-chip .who {
		margin: 0;
	}
	.club-panel {
		grid-column: 1 / -1;
	}
	/* Narrow bill: the club's total sits under its items, the brace is dropped. */
	@container (max-width: 420px) {
		.club {
			grid-template-columns: minmax(0, 1fr);
		}
		.club .brace {
			display: none;
		}
		.club-chip {
			max-width: none;
			grid-template-columns: auto auto 1fr;
			align-items: center;
			justify-items: start;
			gap: 8px;
		}
		.club-chip .who {
			margin-left: auto;
		}
	}
	.item.selected {
		background: color-mix(in srgb, var(--accent) 16%, transparent);
	}
	.shared .dim {
		opacity: 0.4;
	}
	.shared {
		margin: 4px 0 0;
		font-size: 12px;
		color: var(--dim-1);
		overflow-wrap: anywhere;
	}
	.shared.off {
		color: var(--pending);
	}
	.savebar .warn {
		color: var(--pending);
	}
	/* The person's total sits on a bar that fills to their part of the payment. */
	.person {
		position: relative;
		min-width: 0;
		display: grid;
		gap: 2px;
		margin-top: 8px;
		padding: 8px 10px;
		border-radius: var(--r-md);
		background:
			linear-gradient(90deg, color-mix(in srgb, var(--c) 30%, transparent) var(--pct), transparent var(--pct)),
			color-mix(in srgb, var(--c) 8%, transparent);
		transition: background-size var(--t-xslow) var(--ease-spring);
		animation: pw-fill var(--t-xslow) var(--ease-out);
	}
	@keyframes pw-fill {
		from {
			clip-path: inset(0 100% 0 0);
		}
	}
	.prow {
		display: flex;
		flex-wrap: wrap;
		justify-content: space-between;
		gap: 0 12px;
		min-width: 0;
		font-size: 13px;
	}
	.prow.quiet {
		color: var(--dim-1);
		font-size: 12px;
	}
	.prow.big {
		margin-top: 4px;
		font-weight: 700;
		font-size: 14px;
	}
	.pct {
		margin-left: 6px;
		font-weight: 500;
		font-size: 12px;
		color: var(--dim-1);
	}
	@media (prefers-reduced-motion: reduce) {
		.person {
			animation: none;
		}
	}
	.whole {
		display: grid;
		gap: 8px;
		margin-top: 8px;
	}
	.whole .modes {
		display: inline-flex;
		justify-self: start;
		gap: 2px;
		padding: 3px;
		border-radius: var(--r-md);
		background: var(--chip);
	}
	.whole .modes button {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-height: 40px;
		padding: 0 14px;
		border-radius: var(--r-sm);
		font-size: 13px;
		font-weight: 600;
		color: var(--dim-1);
	}
	.whole .modes button.on {
		background: transparent;
		color: var(--accent-text);
	}
	.pcts {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
	}
	.pcts li {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 44px;
	}
	.pcts .nm {
		flex: 1;
		min-width: 0;
		font-size: 14px;
		font-weight: 600;
	}
	.pcts .val {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		color: var(--dim-2);
	}
	.pcts .val input {
		width: 4.5em;
		height: 44px;
		padding: 0 10px;
		border-radius: var(--r-md);
		background: var(--surface);
		color: var(--fg);
		font-size: 16px;
		text-align: right;
	}
	.pcts .val input:disabled {
		opacity: 0.6;
	}
	.pcts .got {
		min-width: 5.5em;
		text-align: right;
		font-size: 13px;
		color: var(--dim-1);
	}
	.pcts .pc {
		margin: 0;
		width: 26px;
		height: 26px;
		font-size: 10px;
	}
	.whole .live {
		margin: 0;
		font-size: 12px;
		color: var(--credit, var(--dim-2));
	}
	.whole .live.off {
		color: var(--pending);
	}
	/* The bill's rows: name + small category badge | Qty | Price | Amount, then who has it. */
	.slip {
		--cols: minmax(0, 1fr) 3.2em 5.6em 5.6em;
		grid-template-columns: minmax(0, 1fr);
	}
	.slip > * {
		min-width: 0;
	}
	.row5 {
		grid-template-columns: var(--cols);
		align-items: baseline;
		column-gap: 10px;
		row-gap: 4px;
	}
	.row5.head {
		color: var(--dim-3);
		font-size: 11px;
		letter-spacing: 0.06em;
		text-transform: uppercase;
		padding-bottom: 6px;
		border-bottom: 1px solid var(--sep);
		margin-bottom: 4px;
	}
	.row5.head .c,
	.row5.head .a {
		text-align: right;
		font-family: inherit;
	}
	.row5.head .a {
		color: var(--credit, var(--accent));
	}
	.row5 .d {
		display: flex;
		align-items: flex-start;
		flex-wrap: nowrap;
		gap: 2px 6px;
		min-width: 0;
	}
	.row5 .name {
		flex: 1 1 auto;
		min-width: 0;
		overflow-wrap: anywhere;
		line-height: 26px;
	}
	.row5 .catmark,
	.row5 .catbtn {
		margin: 0;
		width: 22px;
		height: 22px;
		min-width: 22px;
		min-height: 22px;
		margin-left: auto;
	}
	.catmark,
	.catbtn {
		display: inline-grid;
		place-items: center;
		flex: none;
	}
	.catbtn {
		min-width: 32px;
		min-height: 32px;
		margin: -6px -4px;
		border-radius: 50%;
	}
	.catbtn::after {
		content: '';
		position: absolute;
		inset: -8px;
	}
	.catbtn {
		position: relative;
	}
	.catbtn:active {
		transform: scale(0.94);
	}
	.row5 .c,
	.row5 .a,
	.cfold .cq,
	.cfold .cp,
	.cfold .ca {
		text-align: right;
		font-family: var(--mono);
		font-variant-numeric: tabular-nums;
		font-size: 13px;
		white-space: nowrap;
	}
	.row5 .c,
	.cfold .cq,
	.cfold .cp {
		color: var(--dim-1);
	}
	.row5 .a,
	.cfold .ca {
		color: var(--credit, var(--fg));
		font-weight: 600;
	}
	.cfold .cq,
	.cfold .cp {
		display: flex;
		flex-direction: column;
		align-items: flex-end;
		gap: 2px;
	}
	.cfold .ca,
	.cfold .cn {
		align-self: start;
	}
	.cfold .ln {
		display: block;
	}
	.row5 .under {
		grid-column: 1 / -1;
	}
	.split {
		display: flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
		width: 100%;
	}
	.split .who {
		margin: 0;
		flex: none;
	}
	.split .pc.fade {
		opacity: 0.35;
	}
	.mbar {
		display: flex;
		flex: 1 1 40px;
		min-width: 24px;
		height: 4px;
		border-radius: 2px;
		overflow: hidden;
		gap: 1px;
	}
	.mbar span {
		display: block;
		transition: opacity var(--t-fast) linear;
	}
	.mbar span.fade {
		opacity: 0.25;
	}
	.split .pct {
		flex: 0 0 7em;
		text-align: right;
		min-width: 0;
		font-size: 11px;
		color: var(--dim-1);
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
		font-weight: 600;
	}
	.item.off {
		opacity: 0.3;
	}
	/* Narrow panel: Qty goes first, then Price; the panel's own width decides. */
	@media (max-width: 520px) {
		.edit-btn .lbl,
		.savebar .lbl {
			display: none;
		}
		.edit-btn {
			padding: 0 12px;
		}
	}
	.ttl {
		min-width: 5em;
	}
	.incl {
		display: flex;
		align-items: center;
		gap: 10px;
		min-height: 44px;
		font-size: 13px;
		cursor: pointer;
	}
	.incl input {
		width: 20px;
		height: 20px;
		accent-color: var(--accent);
	}
	.person .link {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		justify-self: start;
		min-height: 36px;
	}
	.eye-btn {
		display: inline-grid;
		place-items: center;
		min-width: 44px;
		min-height: 44px;
		border-radius: 50%;
		color: var(--dim-1);
	}
	.eye-btn[aria-pressed='true'] {
		color: var(--accent);
	}
	.eye-btn:active {
		transform: scale(0.94);
	}
	.how {
		margin-left: auto;
		font-size: 10px;
		white-space: nowrap;
	}
	/* A folded club keeps the bill's columns: Item (A + B) | Qty (1 + 1) | Price (330 + 650) | Amount (980). */
	.cfold {
		display: grid;
		grid-template-columns: var(--cols);
		align-items: baseline;
		column-gap: 10px;
		row-gap: 4px;
		min-height: 44px;
		width: calc(100% + 12px);
		margin: 4px -6px;
		padding: 8px 6px;
		border-radius: var(--r-md);
		background: var(--chip);
		color: var(--fg);
		text-align: left;
		transition: opacity var(--t-fast) linear, background-color var(--t-fast) linear, transform var(--t-fast) var(--ease-settle);
	}
	.cfold.off {
		opacity: 0.3;
	}
	.cfold:hover,
	.cfold:focus-visible {
		background: color-mix(in srgb, var(--chip) 80%, var(--fg) 8%);
	}
	.cfold:active {
		transform: scale(0.99);
	}
	.cfold .cn {
		display: flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
		font-weight: 600;
		font-size: 13px;
	}
	.cfold .cname {
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.cfold .chev {
		flex: none;
		color: var(--dim-2);
	}
	.cfold .ca {
		font-weight: 600;
		color: var(--credit, var(--fg));
	}
	.cfold .ceq {
		display: none;
		grid-column: 1 / -1;
		font-size: 12px;
		color: var(--dim-1);
	}
	.cfold .under {
		grid-column: 1 / -1;
	}
	.cfoldbtn {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		min-height: 36px;
		padding: 0 8px;
		font-size: 12px;
		color: var(--dim-1);
	}
	.xmode {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: 6px;
	}
	.xmode button {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-height: 44px;
		padding: 0 12px;
		border-radius: var(--r-md);
		background: var(--chip);
		font-size: 13px;
		color: var(--dim-1);
	}
	.xmode button.on {
		background: var(--accent-container);
		color: var(--accent-text, var(--fg));
	}
	/* Narrow: Price goes first (it is Amount / Qty); Qty stays. */
	@container (max-width: 330px) {
		.row5,
		.cfold {
			grid-template-columns: minmax(0, 1fr) 2.6em 5.6em;
		}
		.row5 .c:not(.q),
		.cfold .cp {
			display: none;
		}
	}
	@container (max-width: 280px) {
		.row5,
		.cfold {
			grid-template-columns: minmax(0, 1fr) 2.2em 5em;
		}
	}
	.askall { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 10px; margin-top: 8px; padding: 8px 12px; border-radius: var(--r-md); background: var(--raised); font-size: 13px; }
	.askall span { flex: 1 1 200px; }
</style>