<script lang="ts">
	import SplitHow from '#lib/split/SplitHow.svelte';
	import PeoplePicker from '#lib/people/PeoplePicker.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Menu, { type MenuItem } from '#lib/ui/Menu.svelte';
	import Button from '#lib/ui/Button.svelte';
	// The bill splitter for one payment, laid out like Cashew's Bill Splitter: a row of the people in the
	// split, the bill's lines with only the people who had each, and a summary. Choosing who had a line,
	// who is in the split, and importing from Cashew happen in pop-ups (lib/split/Sheet).
	// Same maths and saved detail as the widget's splitter (lib/split).
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import { money } from '#lib/format.ts';
	import { leaveGuard } from '#lib/leave.ts';
	import { load as kept, save as keep } from '#lib/local.ts';
	import { openTransaction } from '#lib/open.ts';
	import { store, M } from '#lib/store.svelte.ts';
	import Sheet from '#lib/ui/Sheet.svelte';
	import ShareSheet from '#lib/split/ShareSheet.svelte';
	import { billExtras, shareModel } from '#lib/split/share.ts';
	import * as S from '#lib/split/state.ts';
	import { matchPersonName, parseCashewSplit, personInitials, splitColor } from '#lib/split/maths.ts';

	const id = $derived(page.params.id ?? '');
	const t = $derived<any>(store.transactions.find((x: any) => x.id === id) ?? null);
	const live = $derived<any>(t ? (store.receiptByTxn[t.id] ?? null) : null);
	// The bill this page works with. One that arrives while a split is typed waits: it would change the amounts.
	let receipt = $state.raw<any>(untrack(() => live));
	const paid = $derived(t ? Math.abs(Number(t.amount)) : 0);
	const lines = $derived(S.billLines(receipt, paid));
	const billWaits = $derived(!!live && live !== receipt && S.billLines(live, paid).map((l) => l.line).join() !== lines.map((l) => l.line).join());
	const r = money;

	let draft = $state<S.Draft>({ people: [], items: [], overrides: {} });
	let loadedFor = '';
	let baseJson = $state(''); // the split as it is saved
	// The bill has not arrived yet: saving now would store the single "Whole bill" line over an itemised split.
	const waitingBill = $derived(!!t && !live && Number(t.bills ?? t.billCount ?? 0) > 0);
	$effect(() => {
		const next = S.billLines(live, paid);
		const key = (t?.id ?? '') + '|' + next.map((l) => l.line).join(',');
		// A refresh of the same payment never replaces what is being typed.
		const typing = untrack(() => !!loadedFor && loadedFor.split('|')[0] === (t?.id ?? '') && JSON.stringify(draft) !== baseJson);
		if (key === loadedFor || !typing) receipt = live;
		if (t && key !== loadedFor && !typing) {
			loadedFor = key;
			draft = S.load(t.split, next);
			baseJson = JSON.stringify(draft);
			// Amounts worked out from the saved split, not typed here: changing who had what frees them.
			const typedTotals = !!t.split?.detail && !t.split.detail.derived;
			held = !typedTotals && Object.keys(draft.overrides).length ? { items: ticks(draft), overrides: JSON.stringify(draft.overrides) } : null;
		}
	});
	/** Leave what was typed and split the bill that came, item by item. */
	function takeBill() {
		draft = JSON.parse(baseJson);
		loadedFor = '';
		receipt = live;
		draft = S.load(t.split, S.billLines(live, paid));
		loadedFor = t.id + '|' + S.billLines(live, paid).map((l) => l.line).join(',');
		baseJson = JSON.stringify(draft);
		held = null;
	}
	const ticks = (d: S.Draft) => JSON.stringify([d.people, d.items]);
	let held = $state<{ items: string; overrides: string } | null>(null);
	$effect(() => {
		if (!held) return;
		if (JSON.stringify(draft.overrides) !== held.overrides) held = null;
		else if (ticks(draft) !== held.items) {
			held = null;
			draft = S.resetOverrides(draft);
		}
	});
	const paidBack = $derived<string[]>((t?.split?.people ?? []).filter((p: any) => p.settled).map((p: any) => p.person));
	const st = $derived(t && draft.items.length ? S.splitState(draft, lines, paid) : null);
	const res = $derived<any>(st?.res ?? null);
	const dirty = $derived(!!baseJson && JSON.stringify(draft) !== baseJson);
	leaveGuard(() => dirty, 'This split is not saved. Go again to leave without it.', 'split');
	// the rows shown and ticked: the lines, each club of lines as one
	const rws = $derived(S.rows(draft, lines));
	/** One line that is all of the payment: nothing to split by item. */
	const solo = $derived(lines.length === 1 && Math.abs(lines[0].amount - Math.abs(paid)) < 0.01);
	let clubbing = $state(false);
	let clubPick = $state<number[]>([]);
	function pickLine(l: S.Row) {
		if (l.members) return;
		const n = l.line as number;
		clubPick = clubPick.includes(n) ? clubPick.filter((x) => x !== n) : [...clubPick, n];
	}
	function doClub() {
		draft = S.club(draft, lines, clubPick);
		clubPick = [];
		clubbing = false;
	}
	const extraLines = $derived(billExtras(receipt));
	const order = $derived(res?.youOut ? [...draft.people] : ['You', ...draft.people]);
	const color = (n: string) => splitColor(n, order);
	const ini = (n: string) => (n === 'You' ? 'You' : personInitials(n));
	const saved = $derived<Record<string, any>>(Object.fromEntries((t?.split?.people ?? []).map((p: any) => [p.person, p])));
	const totalOf = (n: string) => (n === 'You' ? (res?.mine ?? 0) : (res?.shares?.[n] ?? 0));
	/** One person's rupees on one line (before tax and charges). */
	function lineShare(tk: S.Tick, l: S.Row, n: string) {
		if (n === 'You' && tk.mode === 'amount' && !tk.people.includes('You')) return Math.max(0, l.amount - tk.people.reduce((a, p) => a + (Number(tk.values[p]) || 0), 0));
		if (!tk.people.includes(n)) return 0;
		if (tk.mode === 'amount') return Number(tk.values[n]) || 0;
		if (tk.mode === 'percent' && tk.people.length > 1) return (l.amount * (Number(tk.values[n]) || 0)) / 100;
		const w = (p: string) => (tk.mode === 'even' ? 1 : Math.max(0, Number(tk.values[p]) || 0));
		const tot = tk.people.reduce((a, p) => a + w(p), 0);
		return tot > 0 ? (l.amount * w(n)) / tot : 0;
	}
	function setLine(i: number, people: string[]) {
		draft = { ...draft, items: draft.items.map((x, k) => (k === i ? { ...x, people: [...people], mode: 'even' as S.Mode, values: {} } : x)) };
	}

	// ---- the two views: on a phone items or people, on a PC a list or a table
	let tab = $state<'items' | 'people'>('items');
	let table = $state(kept('pw.splitTable') === '1');
	/** Split item by item among people: only then there is something to switch. */
	const byItem = $derived(!solo && !draft.whole && draft.people.length > 0);
	const asTable = $derived(store.wide && table && byItem && !clubbing);
	const setTable = (on: boolean) => keep('pw.splitTable', (table = on) ? '1' : null);
	/** A line that nobody has stays with me. */
	const cell = (tk: S.Tick, l: S.Row, n: string) => (n === 'You' && !tk.people.length ? l.amount : lineShare(tk, l, n));
	/** What the lines do not explain: tax and charges, and a total typed by hand. */
	const restOf = (n: string) => totalOf(n) - rws.reduce((a, l, i) => a + (draft.items[i] ? cell(draft.items[i], l, n) : 0), 0);

	// A person picked in the top row lights up their lines.
	let focusP = $state<string | null>(null);

	// ---- pop-ups
	let sheet = $state<'' | 'people' | 'line' | 'import' | 'person' | 'share'>(page.url.searchParams.get('import') === '1' ? 'import' : '');
	let lineIx = $state(0);
	let personSel = $state('');
	// Only the picked person's lines, with their tax part and what share of the payment it is.
	let onlyFocus = $state(false);
	const open = (name: typeof sheet) => (sheet = name);
	const openLine = (i: number) => { lineIx = i; open('line'); };
	const openPerson = (n: string) => { personSel = n; open('person'); };
	const close = () => (sheet = '');

	// ---- people
	let picker = $state<PeoplePicker>();
	function togglePerson(name: string) {
		if (draft.people.includes(name)) draft = S.removePerson(draft, name);
		else draft = S.addPerson(draft, name);
	}

	let groupName = $state('');
	let armGroup = $state('');
	function useGroup(g: any) {
		let d = draft;
		for (const m of g.members) d = S.addPerson(d, m);
		draft = d;
	}
	function delGroup(name: string) {
		if (armGroup !== name) { armGroup = name; setTimeout(() => armGroup === name && (armGroup = ''), 3000); return; }
		store.deleteGroup(name);
		armGroup = '';
	}

	// ---- totals
	function typed(name: string, v: string) {
		const n = parseFloat(v.replace(/[₹,\s]/g, ''));
		if (solo && !draft.whole) draft = S.setWhole(draft, { mode: 'amount', values: {} });
		draft = S.setOverride(draft, name, Number.isFinite(n) ? n : null);
	}
	function creditFor(share: number) {
		if (!t) return null;
		const end = new Date(t.date);
		end.setDate(end.getDate() + 60);
		const until = end.toISOString().slice(0, 10);
		return store.transactions.find((x: any) => x.amount > 0 && x.date >= t.date && x.date <= until && Math.abs(x.amount - share) < 1) ?? null;
	}

	// ---- import
	let pasted = $state('');
	const parsed = $derived<any>(pasted.trim() ? parseCashewSplit(pasted) : null);
	let me = $state('');
	let names = $state<Record<string, string>>({});
	$effect(() => {
		if (!parsed) return;
		const list = store.people.map((p: any) => p.name);
		const m: Record<string, string> = {};
		// keep the names the user already chose; only new ones are guessed
		const prev = untrack(() => names);
		for (const p of parsed.people) m[p.name] = prev[p.name] ?? (matchPersonName(p.name, list) || '');
		names = m;
	});
	let importNote = $state('');
	function doImport() {
		if (!parsed) return;
		const out = S.applyImport(parsed, me, names, lines);
		draft = out.draft;
		importNote = `Imported. ${out.matched} of ${lines.length} lines matched` + (out.unmatched.length ? `; not on the bill: ${out.unmatched.join(', ')}` : '') + '.';
		close();
	}

	// ---- save
	const payload = $derived(st?.ok ? S.savePayload(draft, lines, paid) : null);
	let saving = $state(false);
	/** Why Save is off, in words; '' when it is on. */
	const why = $derived(
		waitingBill ? 'The bill is still loading.'
		: paidBack.length ? `${paidBack.join(', ')} paid back. Undo that first to change the split.`
		: st?.problem ? st.problem.text
		: !t?.split && payload && 'unsplit' in payload ? 'Nobody else has a part yet.'
		: store.offline ? 'Needs the server. Your changes stay on this page.'
		: ''
	);
	function fix() {
		const p = st?.problem;
		if (p?.line !== undefined) openLine(rws.findIndex((x) => x.line === p.line));
		else if (p?.person) openPerson(p.person);
	}
	/** True: saved. When it was not, the page stays with the draft. */
	async function saveNow(): Promise<boolean> {
		if (!t || !payload || why || saving) return false;
		const now = JSON.stringify(draft);
		saving = true;
		const ok = 'unsplit' in payload ? await store.unsplitTxn(t.id) : await store.splitTxn(t.id, payload.people, payload.detail);
		saving = false;
		if (ok) baseJson = now;
		return ok;
	}
	async function save() {
		if (await saveNow()) goBack();
	}
	// Back to where the user came from; with no such page, to the payment.
	function goBack() {
		if (store.navigated) history.back();
		else openTransaction(id);
	}
	async function remove() {
		if (!(await store.unsplitTxn(t.id))) return;
		baseJson = JSON.stringify(draft);
		goBack();
	}
	/** One press that changes many lines: it says so, with Undo. */
	function all(next: S.Draft, say: string) {
		const before = draft;
		draft = next;
		// Undo gives each line back what it had, and keeps who joined since.
		store.toast(say, '', undefined, 'split', () => {
			const here = (n: string) => n === 'You' || draft.people.includes(n);
			const old = new Map(before.items.map((x) => [x.line, x]));
			draft = {
				...draft,
				overrides: Object.fromEntries(Object.entries(before.overrides).filter(([n]) => here(n))),
				whole: before.whole ? { ...before.whole, values: Object.fromEntries(Object.entries(before.whole.values).filter(([n]) => here(n))) } : undefined,
				items: draft.items.map((x) => { const o = old.get(x.line); return o ? { ...o, people: o.people.filter(here) } : x; })
			};
		});
	}
	const MODES: [S.Mode, string][] = [['even', 'Even'], ['percent', '%'], ['amount', '₹'], ['shares', 'Shares']];
	const curLine = $derived(rws[lineIx]);
	// Share what is on the screen, and only when it adds up.
	const sm = $derived(
		st?.ok && draft.people.length
			? shareModel(M.transactionDisplayName(t, store.merchantNames), M.formatFullDate(t.date), { paid, detail: S.resolved(draft, paid), myShare: res.mine, people: draft.people.map((n) => ({ person: n, share: res.shares[n] ?? 0, settled: !!saved[n]?.settled })) }, receipt)
			: null
	);
	let shareWho = $state('');
	/** The ⋯ menu: what fits this split now. */
	const more = $derived<MenuItem[]>([
		...(draft.people.length ? [{ icon: 'join' as const, label: 'Share the split', disabled: !sm, run: () => { shareWho = ''; open('share'); } }] : []),
		{ icon: 'down', label: 'Import from Cashew', run: () => open('import') },
		{ icon: 'users', label: 'Share every line with everyone', run: () => all(S.setAll(draft, 'everyone'), 'Every line is shared by everyone.') },
		{ icon: 'check', label: 'Make every line mine', run: () => all(S.setAll(draft, 'mine'), 'Every line is yours.') },
		...(draft.people.length ? [{ icon: 'percent' as const, label: S.includesMe(draft) ? 'Leave me out' : 'Include me again', run: () => all(S.setIncludeMe(draft, !S.includesMe(draft)), S.includesMe(draft) ? 'You have no part now.' : 'You are on every line again.') }] : []),
		...(Object.keys(draft.overrides).length ? [{ icon: 'undo' as const, label: 'Clear typed totals', run: () => all(S.resetOverrides(draft), 'The totals follow the lines again.') }] : []),
		...(t?.split && !paidBack.length ? [{ icon: 'trash' as const, label: 'Remove split', ask: 'Remove it? Press again', danger: true, run: remove }] : [])
	]);
	const curTick = $derived(draft.items[lineIx]);
</script>

{#snippet avatars(list: string[], max: number)}
	<span class="stack">
		{#each list.slice(0, list.length > max ? max - 1 : max) as n (n)}<span class="av sm" style="--c:{color(n)}" title={n}>{n === 'You' ? 'Y' : ini(n)}</span>{/each}
		{#if list.length > max}<span class="av sm more">+{list.length - max + 1}</span>{/if}
	</span>
{/snippet}

{#snippet reason()}
	{#if why}
		<div class="why" class:bad={why === st?.problem?.text} role="status"><span>{why}</span>{#if st?.problem && why === st.problem.text && (st.problem.line !== undefined || st.problem.person)}<Button small onclick={fix}>Fix</Button>{/if}</div>
	{/if}
{/snippet}

<svelte:window onkeydown={(e) => { if (e.key === 'Enter' && (e.ctrlKey || e.metaKey) && !sheet) { e.preventDefault(); void save(); } }} />

<main class="pw-page page" class:wide={store.wide}>
	{#if !t}
		<PageHeader title="Split" back="/transactions" backLabel="Back to the payments" />
		{#if store.snap}<EmptyState title="This payment is not in the list" text="It may be hidden as a copy, or removed."><Button href="/transactions">All payments</Button></EmptyState>
		{:else}<Skeleton rows={4} />{/if}
	{:else}
		<PageHeader title={M.transactionDisplayName(t, store.merchantNames)} back="/transactions" backLabel="Back to the payments" sub="{M.formatFullDate(t.date)}{dirty ? ' · not saved' : t.split ? '' : ' · not split yet'}">
			{#snippet actions()}
				<span class="fig num">{r(paid)}</span>
				<Menu items={more} />
			{/snippet}
		</PageHeader>

		{#if billWaits}
			<div class="came" role="status"><span>{live.items?.length ? 'The bill came in while you typed.' : 'The bill changed while you typed.'} Your split stays as it is.</span><Button small kind="tonal" onclick={takeBill}>Split by its items</Button></div>
		{/if}

		<!-- the people in the split, one row; + opens the people pop-up -->
		<div class="people" role="group" aria-label="People in the split">
			{#each order as n (n)}
				<button class="person" class:on={focusP === n} class:dim={focusP && focusP !== n} style="--c:{color(n)}" aria-pressed={focusP === n} onclick={() => (focusP = focusP === n ? null : n)} title="{n}: {r(totalOf(n))}">
					<span class="av lg">{ini(n)}</span>
					<span class="pn">{n === 'You' ? 'You' : n.split(' ')[0]}</span>
					<span class="pt">{r(totalOf(n))}</span>
				</button>
			{/each}
			<button class="person add" onclick={() => open('people')} aria-label="Add or remove people">
				<span class="av lg plus"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg></span>
				<span class="pn">People</span>
			</button>
		</div>
		{#if paidBack.length}<p class="note" role="status">{paidBack.join(', ')} already paid back. To change this split, first press Undo next to {paidBack.length > 1 ? 'their names' : 'that name'} on the payment.</p>{/if}
		{#if importNote}<p class="note">{importNote}</p>{/if}

		<div class="grid" class:tabled={asTable}>
			<div class="left">
				{#if draft.people.length && !paidBack.length}
					<div class="card howcard"><SplitHow whole={draft.whole ?? null} people={draft.people} {paid} items={!solo} {color} onpick={(w) => (draft = S.setWhole(draft, w))} /></div>
				{/if}
				{#if byItem}
					{#if store.wide}<div class="views"><Segment label="View" value={asTable ? 'table' : 'list'} onpick={(v: string) => setTable(v === 'table')} options={[{ id: 'list', label: 'List' }, { id: 'table', label: 'Table' }]} /></div>
					{:else}<Segment full label="View" value={tab} onpick={(v: string) => (tab = v as typeof tab)} options={[{ id: 'items', label: `Items ${rws.length}` }, { id: 'people', label: `People ${order.length}` }]} />{/if}
				{/if}
			{#if asTable}
				<section class="card tablecard" aria-label="Bill lines">
					<table>
						<thead><tr><th scope="col" class="it">Item</th>{#each order as n (n)}<th scope="col" class:on={focusP === n} title={n}><span class="av" style="--c:{color(n)}">{ini(n)}</span><span class="tn">{n === 'You' ? 'You' : n.split(' ')[0]}</span></th>{/each}<th scope="col" class="tt">Amount</th></tr></thead>
						<tbody>
							{#each rws as l, i (l.line)}
								{@const tk = draft.items[i]}
								{#if tk}
									<tr class:bad={st?.lines[l.line]}>
										<th scope="row" class="it"><button onclick={() => openLine(i)} title="How {l.description} is shared">{l.description}{#if S.qtyText(l)}<span class="q">&nbsp;{S.qtyText(l).trim()}</span>{/if}{#if st?.lines[l.line]}<span class="lbad">{st.lines[l.line]}</span>{/if}</button></th>
										{#each order as n (n)}
											{@const v = cell(tk, l, n)}
											{@const has = tk.people.includes(n) || v > 0}
											<td class:on={focusP === n}><button class="cell" class:has style="--c:{color(n)}" aria-pressed={has} aria-label="{n}, {l.description}: {has ? r(v) : 'not in it'}" disabled={paidBack.length > 0} onclick={() => (draft = S.toggle(draft, l.line, n))}>{has ? r(v) : '–'}</button></td>
										{/each}
										<td class="tt">{r(l.amount)}</td>
									</tr>
								{/if}
							{/each}
							{#if res && order.some((n) => Math.abs(restOf(n)) >= 0.01)}
								<tr class="soft"><th scope="row" class="it">{Object.keys(draft.overrides).length ? 'Tax, charges, typed totals' : 'Tax and charges'}</th>{#each order as n (n)}<td class:on={focusP === n}>{r(restOf(n))}</td>{/each}<td class="tt">{r(paid - rws.reduce((a, l) => a + l.amount, 0))}</td></tr>
							{/if}
						</tbody>
						<tfoot><tr><th scope="row" class="it">Total</th>{#each order as n (n)}<td class:on={focusP === n}>{#if n === 'You'}{r(totalOf(n))}{:else}<button class="tot-b" onclick={() => openPerson(n)}>{r(totalOf(n))}</button>{/if}</td>{/each}<td class="tt">{r(paid)}</td></tr></tfoot>
					</table>
				</section>
			{:else if !(solo && draft.people.length && !paidBack.length) && (store.wide || !byItem || tab === 'items')}
			<section class="card" aria-label="Bill lines">
				{#if lines.length > 1 && !draft.whole}
					<div class="clubbar">
						<span class="hint">{clubbing ? `Tap the lines to club (${clubPick.length} picked)` : (draft.clubs?.length ? `${draft.clubs.length} club${draft.clubs.length > 1 ? 's' : ''} · split as one line` : 'Split some lines as one?')}</span>
						{#if clubbing}<Button onclick={() => { clubbing = false; clubPick = []; }}>Cancel</Button>{/if}
						<Button disabled={clubbing && clubPick.length < 2} onclick={() => (clubbing ? doClub() : (clubbing = true))}>{clubbing ? `Club ${clubPick.length}` : 'Club items'}</Button>
					</div>
				{/if}
				{#if focusP}
					<div class="onlybar"><Button pressed={onlyFocus} onclick={() => (onlyFocus = !onlyFocus)}>Only {focusP === 'You' ? 'mine' : focusP.split(' ')[0]}</Button></div>
				{/if}
				<ul class="lines">
					{#each rws as l, i (l.line)}
						{@const tk = draft.items[i]}
						{#if tk && !(onlyFocus && focusP && !draft.whole && !tk.people.includes(focusP))}
							{@const mine = focusP ? lineShare(tk, l, focusP) : 0}
							<li class:off={focusP && !draft.whole && !tk.people.includes(focusP)} class:bad={st?.lines[l.line]}>
								<button class="line" class:picked={clubbing && clubPick.includes(l.line as number)} aria-pressed={clubbing && !l.members ? clubPick.includes(l.line as number) : undefined} disabled={solo} onclick={() => (clubbing ? pickLine(l) : openLine(i))}>
									<span class="ln">{#if clubbing && !l.members}<span class="tk" class:on={clubPick.includes(l.line as number)} aria-hidden="true">{#if clubPick.includes(l.line as number)}<Icon name="check" size={12} />{/if}</span>{/if}{#if l.members}<span class="club">club</span> {/if}{l.description}{#if S.qtyText(l)}<span class="q">&nbsp;{S.qtyText(l).trim()}</span>{/if}</span>
									<span class="la">{#if focusP && mine > 0 && !draft.whole && !solo}<b>{r(mine)}</b><span class="of">&nbsp;of&nbsp;</span>{/if}{r(l.amount)}</span>
									<span class="lw">
										{#if draft.whole || solo}<!-- the split is above -->
										{:else if tk.people.length === 0 || (tk.people.length === 1 && tk.people[0] === 'You')}<span class="yours">Yours</span>
										{:else}{@render avatars(tk.people, 5)}{#if tk.people.length > 1}<span class="mode">{tk.mode === 'even' ? 'even' : tk.mode === 'percent' ? 'by %' : tk.mode === 'amount' ? 'by ₹' : 'by shares'}</span>{/if}{/if}
									</span>
									{#if st?.lines[l.line]}<span class="lbad">{st.lines[l.line]}</span>{/if}
									{#if tk.people.length > 1 && !draft.whole && !solo}
										<span class="bar" aria-hidden="true">{#each tk.people as p (p)}{@const v = lineShare(tk, l, p)}{#if v > 0}<span class:lit={focusP === p} class:fade={focusP && focusP !== p} style="flex:{v};background:{color(p)}"></span>{/if}{/each}</span>
									{/if}
								</button>
							</li>
						{/if}
					{/each}
					{#if res && Math.abs(res.extras) >= 0.01}
						<li class="quiet"><span>Tax and charges <span class="hint" class:gone={draft.whole}>· {res.sharing.length < 2 ? '' : res.extrasMode === 'percent' ? 'by what each had' : `equal, ${res.sharing.length} people`}</span></span><span class="la">{r(res.extras)}</span></li>
					{/if}
					<li class="quiet total"><span>Paid</span><span>{r(paid)}</span></li>
				</ul>
				{#if focusP}
					{@const fb = S.breakdown(draft, lines, paid, focusP, extraLines)}
					<div class="fpart" style="--pct: {Math.min(100, S.personPct(fb.total, paid))}%; --c: {color(focusP)}">
						{#each fb.extras as x (x.label)}<div class="quiet"><span>{x.label}</span><span>{r(x.amount)}</span></div>{/each}
						<div class="big"><span>{focusP === 'You' ? 'Your' : focusP.split(' ')[0] + "'s"} total</span><span>{r(fb.total)} <span class="of">{S.personPct(fb.total, paid)}% of {r(paid)}</span></span></div>
					</div>
				{/if}
			</section>
			{/if}
			</div>

			{#if store.wide || !byItem || tab === 'people'}
			<aside class="card summary" aria-label="Summary">
				<h2>Who owes what</h2>
				{#if res}
					<ul class="sum-list">
						{#each order as n (n)}
							{@const sv = saved[n]}
							<li class:on={focusP === n}>
								<button class="srow" onclick={() => (n === 'You' ? ((focusP = focusP === n ? null : n), (tab = 'items')) : openPerson(n))}>
									<span class="av" style="--c:{color(n)}">{ini(n)}</span>
									<span class="sn">{n === 'You' ? 'You' : n}
										<span class="hint">{n === 'You' ? 'your part' : sv?.settled ? 'paid back' : sv ? 'owes you' : 'new'}{draft.overrides[n] !== undefined ? ` · typed, lines say ${r(res.computed[n] ?? 0)}` : ''}</span>
									</span>
									<span class="sa" class:ok={sv?.settled}>{r(totalOf(n))}</span>
								</button>
							</li>
						{/each}
					</ul>
					{#if !why}<p class="check" role="status">Adds up to {r(res.total)}</p>{/if}
					{#if store.wide}
						{@render reason()}
						<div class="acts">
							<Button onclick={goBack}>Cancel</Button>
							<Button kind="main" busy={saving} disabled={!!why || !payload} onclick={save}>{saving ? 'Saving…' : 'Save split'}</Button>
						</div>
					{/if}
				{/if}
			</aside>
			{/if}
		</div>

		{#if res && !store.wide}
			<div class="dock">
				{#if why}{@render reason()}{:else}<span class="dock-fig"><span class="hint">Your part</span>{r(res.mine)}</span>{/if}
				<Button kind="main" busy={saving} disabled={!!why || !payload} onclick={save}>{saving ? 'Saving…' : 'Save split'}</Button>
			</div>
		{/if}

		<!-- pop-ups -->
		{#if sheet === 'line' && curLine && curTick}
			<Sheet title={curLine.description} sub="{r(curLine.amount)}{curLine.qty && curLine.qty !== 1 ? ' · ' + curLine.qty + ' × ' + r(curLine.rate ?? 0) : ''}" onclose={close}>
				<div class="how"><Segment full label="How it is shared" value={curTick.mode} onpick={(m) => (draft = S.setMode(draft, curLine.line, curLine.amount, m))} options={MODES.map(([id, label]) => ({ id, label }))} /></div>
				<ul class="pick">
					{#each order as p (p)}
						{@const on = curTick.people.includes(p)}
						<li>
							<label class="prow" class:on>
								<input type="checkbox" checked={on} onchange={() => (draft = S.toggle(draft, curLine.line, p))} />
								<span class="av" style="--c:{on ? color(p) : 'var(--track)'}">{ini(p)}</span>
								<span class="pname">{p === 'You' ? 'You' : p}</span>
								{#if on && curTick.mode !== 'even' && (curTick.people.length > 1 || curTick.mode === 'amount')}
									<span class="vin"><input type="number" inputmode="decimal" min="0" step="any" value={curTick.values[p] ?? 0} onclick={(e) => e.preventDefault()} oninput={(e) => (draft = S.setValue(draft, curLine.line, p, Number(e.currentTarget.value)))} aria-label={p} /><span>{curTick.mode === 'percent' ? '%' : curTick.mode === 'shares' ? '×' : '₹'}</span></span>
								{/if}
								<span class="pv">{on && curTick.mode !== 'amount' ? r(lineShare(curTick, curLine, p)) : ''}</span>
							</label>
						</li>
					{/each}
				</ul>
				{#snippet foot()}
					{@const gap = st?.left[curLine.line] ?? 0}
					<div class="rest" class:bad={st?.lines[curLine.line]} role="status">
						{#if st?.lines[curLine.line]}
							<span>{st.lines[curLine.line]}</span>
							{#if gap > 0}<span class="give">Give it to {#each curTick.people as p (p)}<Button small onclick={() => (draft = S.setValue(draft, curLine.line, p, Math.round(((curTick.values[p] ?? 0) + gap) * 100) / 100))}>{p === 'You' ? 'You' : p.split(' ')[0]}</Button>{/each}</span>{/if}
						{:else if !curTick.people.length}Nobody has this. It stays with you.
						{:else}Adds up to {r(curLine.amount)}{/if}
					</div>
					<Button onclick={() => setLine(lineIx, order)}>Everyone</Button>
					<Button onclick={() => setLine(lineIx, ['You'])}>Only me</Button>
					<span class="grow"></span>
					{#if curLine?.members}<Button onclick={() => { draft = S.unclub(draft, lines, curLine.line as string); close(); }}>Split them again</Button>{/if}
					{#if lineIx < rws.length - 1}<Button onclick={() => (lineIx += 1)}>Next</Button>{/if}
					<Button kind="main" onclick={close}>Done</Button>
				{/snippet}
			</Sheet>
		{/if}

		{#if sheet === 'people'}
			<Sheet title="People" sub="{order.length} in this split" onclose={close}>
				{#if store.groups.length}
					<div class="groups">
						{#each store.groups as g (g.name)}
							<span class="grp"><button class="chip" onclick={() => useGroup(g)} title={g.members.join(', ')}>{g.name} <span class="hint">{g.members.length}</span></button><button class="icon-btn xs" class:armed={armGroup === g.name} aria-label="Delete group {g.name}" title={armGroup === g.name ? 'Click again to delete' : 'Delete group'} onclick={() => delGroup(g.name)}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg></button></span>
						{/each}
					</div>
				{/if}
				<PeoplePicker bind:this={picker} on={draft.people} ontoggle={togglePerson} color={(n) => color(n)} />
				{#snippet foot()}
					{#if draft.people.length > 1}
						<input class="gname" placeholder="Name of the group" bind:value={groupName} aria-label="Group name" />
						<Button disabled={!groupName.trim()} onclick={() => { store.saveGroup(groupName, draft.people); groupName = ''; }}>Save group</Button>
					{:else}<span class="grow"></span>{/if}
					<Button kind="main" onclick={() => { picker?.finish(); close(); }}>Done</Button>
				{/snippet}
			</Sheet>
		{/if}

		{#if sheet === 'person' && personSel}
			{@const sv = saved[personSel]}
			<Sheet title={personSel} sub={sv ? (sv.settled ? 'Paid back' : 'Owes ' + r(sv.share)) : 'Not saved yet'} onclose={close}>
				<label class="field-l">Total
					<span class="tot">
						<input inputmode="decimal" value={totalOf(personSel)} onchange={(e) => typed(personSel, e.currentTarget.value)} aria-label="Total" />
						{#if draft.overrides[personSel] !== undefined}<Button onclick={() => (draft = S.setOverride(draft, personSel, null))}>Use the lines</Button>{/if}
					</span>
				</label>
				<p class="hint">A total that you type stays. The others share the rest.</p>
				{@const bd = S.breakdown(draft, lines, paid, personSel, extraLines)}
				{@const names = Object.fromEntries(rws.map((x) => [x.line, x.description]))}
				{#if !draft.whole && !solo}
				<h3>Lines</h3>
				<ul class="mini">
					{#each bd.lines as l (l.line)}<li><span>{names[l.line] ?? 'Item'}{#if l.of > l.amount + 0.005}<span class="hint"> · of {r(l.of)}</span>{/if}</span><span class="la">{r(l.amount)}</span></li>{/each}
					{#each bd.extras as x (x.label)}<li class="quiet"><span>{x.label}</span><span class="la">{r(x.amount)}</span></li>{/each}
					{#if Math.abs(bd.adjust) >= 0.01}<li class="quiet"><span>{Math.abs(bd.adjust) < 0.05 ? 'Rounding' : 'Change to the typed total'}</span><span class="la">{r(bd.adjust)}</span></li>{/if}
					<li class="total"><span>Total</span><span class="la">{r(bd.total)}</span></li>
				</ul>
				{/if}
				{#snippet foot()}
					<Button kind="danger" onclick={() => { draft = S.removePerson(draft, personSel); close(); }}>Remove</Button>
					{#if sm}<Button onclick={() => { shareWho = personSel; sheet = 'share'; }}>Share</Button>{/if}
					<span class="grow"></span>
					{#if sv}
						{#if sv.settled}<Button onclick={() => store.unsettleSplit(t.id, personSel)}>Undo paid back</Button>
						{:else}{@const c = creditFor(sv.share)}<Button kind="main" onclick={() => { store.settleSplit(t.id, personSel, c?.id ?? ''); close(); }}>Paid back{c ? ' · ' + M.formatShortDate(c.date) : ' in cash'}</Button>{/if}
					{:else}<Button kind="main" onclick={close}>Done</Button>{/if}
				{/snippet}
			</Sheet>
		{/if}

		{#if sheet === 'share' && sm}<ShareSheet m={sm} person={shareWho} onclose={close} onsave={dirty || !t.split ? saveNow : undefined} />{/if}

		{#if sheet === 'import'}
			<Sheet title="Import from Cashew" sub="Paste the Summary from Cashew's Bill Splitter" onclose={close}>
				<textarea rows="7" bind:value={pasted} placeholder="Summary&#10;Total  •  ₹…" aria-label="Cashew summary"></textarea>
				{#if pasted.trim() && !parsed}<p class="warn">This is not a Cashew summary. Copy it from Bill Splitter › Summary.</p>{/if}
				{#if parsed}
					<label class="field-l">Which one is you?
						<select bind:value={me}><option value="">None of them</option>{#each parsed.people as p (p.name)}<option value={p.name}>{p.name}</option>{/each}</select>
					</label>
					<ul class="map">
						{#each parsed.people.filter((p: any) => p.name !== me) as p (p.name)}
							<li><span class="mn">{p.name}<span class="hint">{r(p.total)}</span></span>
								<select bind:value={names[p.name]} aria-label="Who {p.name} is"><option value="">Keep “{p.name}”</option>{#each store.people as k (k.name)}<option value={k.name}>{k.name}</option>{/each}</select>
							</li>
						{/each}
					</ul>
				{/if}
				{#snippet foot()}
					<span class="grow"></span>
					<Button onclick={close}>Cancel</Button>
					<Button kind="main" disabled={!parsed} onclick={doImport}>Import{parsed ? ' ' + parsed.people.length + ' people' : ''}</Button>
				{/snippet}
			</Sheet>
		{/if}
	{/if}
</main>

<style>
	.tk { display: inline-grid; place-items: center; width: 18px; height: 18px; margin-right: 8px; border: 1.5px solid var(--border-normal); border-radius: var(--r-xs, 5px); vertical-align: -4px; }
	.tk.on { border-color: transparent; background: var(--accent); color: var(--on-accent, #1a1204); }
	.page { display: block; }
	.page.wide { max-width: 1240px; }
	@media (min-width: 1600px) { .page.wide { max-width: 1480px; } }
	.page:not(.wide) { max-width: 560px; padding-bottom: 110px; }
	button, label, input { touch-action: manipulation; -webkit-tap-highlight-color: transparent; }
	svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }

	.fig { font-size: 20px; font-weight: 700; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
	.icon-btn { display: grid; place-items: center; width: 36px; height: 36px; padding: 0; border: 0; border-radius: var(--r-md); background: var(--chip); color: var(--fg); cursor: pointer; transition: background 120ms; }
	@media (hover: hover) { .icon-btn:hover { background: var(--chip-hover); } }
	.icon-btn.xs { width: 22px; height: 22px; background: none; color: var(--dim-3); }
	.icon-btn.xs svg { width: 13px; height: 13px; }
	.icon-btn.armed { color: var(--debit); background: var(--debit-container); }

	/* the people row */
	.people { display: flex; gap: 4px; overflow-x: auto; margin: 16px -4px 0; padding: 2px 4px 6px; scrollbar-width: none; }
	.people::-webkit-scrollbar { display: none; }
	.person { flex: none; display: grid; justify-items: center; gap: 3px; width: 68px; padding: 6px 2px; border: 0; border-radius: var(--r-lg); background: none; color: var(--fg); font: inherit; cursor: pointer; transition: background 120ms, opacity 180ms; }
	@media (hover: hover) { .person:hover { background: var(--fill-hover); } }
	.person.on { background: var(--row-selected); }
	.person.dim { opacity: .45; }
	.pn { max-width: 64px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; font-weight: 600; }
	.pt { font-family: var(--mono); font-size: 11px; font-weight: 700; color: var(--dim-2); font-variant-numeric: tabular-nums; }
	.person.add .pn { color: var(--dim-2); font-weight: 400; }
	.note { margin: 4px 0 0; color: var(--dim-2); font-size: 12px; }

	.av { display: inline-grid; place-items: center; flex: none; width: 24px; height: 24px; border-radius: 50%; background: var(--c); color: #111; font-size: 10px; font-weight: 800; letter-spacing: -.02em; }
	.av.lg { width: 44px; height: 44px; font-size: 14px; transition: transform 120ms; }
	@media (hover: hover) { .person:hover .av.lg { transform: scale(1.05); } }
	.person.on .av.lg { box-shadow: 0 0 0 2px var(--bg), 0 0 0 4px var(--c); }
	.av.plus { background: var(--chip); color: var(--dim-1); }
	.stack { display: inline-flex; }
	.av.sm { width: 20px; height: 20px; font-size: 10px; box-shadow: 0 0 0 2px var(--surface); }
	.av.sm + .av.sm { margin-left: -6px; }
	.av.more { background: var(--raised); color: var(--dim-1); width: auto; min-width: 20px; padding: 0 5px; border-radius: var(--r-md); }

	.grid { display: grid; gap: 12px; margin-top: 8px; }
	.wide .grid { grid-template-columns: minmax(0, 1fr) 320px; align-items: start; }
	/* The table takes the whole width; the summary goes below it. */
	.wide .grid.tabled { grid-template-columns: minmax(0, 1fr); }
	.tabled .summary { position: static; justify-self: end; width: 320px; }
	.tabled .sum-list, .tabled h2 { display: none; }
	.views { justify-self: start; }
	.card.tablecard { padding: 0; overflow-x: auto; }
	table { width: 100%; border-collapse: separate; border-spacing: 0; font-size: 13px; }
	th, td { padding: 0 8px; height: 44px; text-align: right; border-top: 1px solid var(--sep); font-variant-numeric: tabular-nums; white-space: nowrap; }
	thead th { height: 64px; border-top: 0; font-weight: 600; color: var(--dim-1); }
	thead .av { margin-left: auto; }
	.tn { display: block; margin-top: 3px; max-width: 84px; margin-left: auto; overflow: hidden; text-overflow: ellipsis; font-size: 12px; }
	td { font-family: var(--mono); font-weight: 600; }
	th.it { position: sticky; left: 0; z-index: 1; min-width: 180px; max-width: 320px; text-align: left; background: var(--surface); font-weight: 600; }
	.tt { position: sticky; right: 0; z-index: 1; background: var(--surface); }
	td.tt { font-weight: 700; }
	th.it button { width: 100%; min-height: 40px; padding: 0; border: 0; background: none; color: inherit; font: inherit; text-align: left; cursor: pointer; overflow: hidden; text-overflow: ellipsis; }
	th.it .lbad { display: block; }
	td.on, th.on { background: var(--row-selected); }
	.cell, .tot-b { min-width: 72px; min-height: 34px; padding: 0 8px; border: 0; border-radius: var(--r-md); background: none; color: var(--dim-3); font: inherit; text-align: right; cursor: pointer; }
	.cell.has { background: color-mix(in srgb, var(--c) 16%, transparent); color: var(--fg); }
	@media (hover: hover) { .cell:not(:disabled):hover { box-shadow: inset 0 0 0 1.5px var(--c); } .tot-b:hover { background: var(--fill-hover); } }
	.cell:disabled { cursor: default; }
	.soft th, .soft td { color: var(--dim-1); font-weight: 400; }
	tfoot th, tfoot td, .tot-b { color: var(--fg); font-weight: 700; font-size: 14px; }
	tr.bad th.it { box-shadow: inset 3px 0 0 var(--debit); }
	.card { padding: 6px 8px 8px; }
	.summary { padding: 12px 12px 14px; }
	.wide .summary { position: sticky; top: 16px; }
	h2 { margin: 0 4px 6px; font-size: 13px; font-weight: 700; color: var(--dim-1); }
	h3 { margin: 16px 0 6px; font-size: 12px; font-weight: 600; color: var(--dim-3); }
	.hint { color: var(--dim-2); font-size: 12px; font-weight: 400; }

	/* bill lines */
	.lines { list-style: none; margin: 0; padding: 0; }
	.lines li { transition: opacity 180ms; }
	.lines li + li { border-top: 1px solid var(--sep); }
	.lines li.off { opacity: .35; }
	.line { display: grid; grid-template-columns: minmax(0, 1fr) auto; gap: 4px 12px; width: 100%; padding: 10px 8px; border: 0; border-radius: var(--r-md); background: none; color: var(--fg); font: inherit; text-align: left; cursor: pointer; transition: background 120ms; }
	@media (hover: hover) { .line:hover { background: var(--fill-hover); } }
	.ln { font-size: 14px; font-weight: 600; line-height: 1.3; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.q { color: var(--dim-2); font-weight: 400; font-size: 12px; }
	.la { font-family: var(--mono); font-size: 13px; font-weight: 700; font-variant-numeric: tabular-nums; white-space: nowrap; text-align: right; }
	.la b { color: var(--accent-text); }
	.of { color: var(--dim-3); font-family: var(--font, inherit); font-weight: 400; font-size: 11px; }
	.lw { grid-column: 1 / -1; display: flex; align-items: center; gap: 8px; min-height: 20px; }
	.yours, .mode { color: var(--dim-2); font-size: 12px; }
	.bar { grid-column: 1 / -1; display: flex; gap: 2px; height: 3px; margin-top: 2px; }
	.bar span { min-width: 3px; border-radius: 2px; transition: opacity 180ms, transform 180ms; }
	.bar span.lit { transform: scaleY(1.8); }
	.bar span.fade { opacity: .25; }
	.quiet { display: flex; justify-content: space-between; padding: 10px 8px; font-size: 13px; color: var(--dim-1); }
	.quiet.total { color: var(--fg); font-weight: 700; font-size: 15px; }
	.quiet.total span:last-child { font-size: 18px; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }

	/* summary */
	.sum-list { list-style: none; margin: 0; padding: 0; }
	.srow { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 10px; width: 100%; padding: 6px; border: 0; border-radius: var(--r-md); background: none; color: var(--fg); font: inherit; text-align: left; cursor: pointer; }
	@media (hover: hover) { .srow:hover { background: var(--fill-hover); } }
	.sum-list li.on .srow { background: var(--row-selected); }
	.sn { display: grid; min-width: 0; font-size: 13px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.sn .hint { font-size: 11px; }
	.sa { font-family: var(--mono); font-size: 13px; font-weight: 700; font-variant-numeric: tabular-nums; }
	.sa.ok { color: var(--credit); }
	.check { display: flex; align-items: center; gap: 6px; margin: 10px 6px 0; font-size: 12px; color: var(--credit); }
	.check::before { content: ''; width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
.gone { display: none; }
	.left { display: grid; gap: 12px; align-content: start; min-width: 0; }
	.card.howcard { padding: 12px; }
	.came { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 12px; margin: 8px 0; padding: 8px 8px 8px 14px; border-radius: var(--r-lg); background: var(--accent-container); color: var(--accent-text); font-size: 14px; }
	.why { flex: 1; display: flex; align-items: center; justify-content: space-between; gap: 8px; min-width: 0; color: var(--dim-1); font-size: 13px; line-height: 1.35; }
	.why.bad { color: var(--debit); }
	.why span { overflow-wrap: anywhere; }
	.summary .why { margin: 10px 6px 0; }
	.lbad { grid-column: 1 / -1; color: var(--debit); font-size: 12px; font-weight: 600; }
	.rest { flex: 1 0 100%; display: grid; gap: 6px; color: var(--credit); font-size: 13px; font-weight: 600; }
	.rest.bad { color: var(--debit); }
	.give { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; color: var(--dim-1); font-weight: 400; }
	.acts { display: flex; gap: 8px; margin-top: 12px; }
	.grow { flex: 1; }

	.dock { position: fixed; z-index: 20; left: 12px; right: 12px; bottom: calc(68px + var(--dock-h, 0px) + env(safe-area-inset-bottom)); max-width: 536px; margin: 0 auto; display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 8px 8px 16px; border-radius: var(--r-lg); background: var(--raised); box-shadow: 0 12px 40px rgb(0 0 0 / .45), 0 2px 8px rgb(0 0 0 / .3); }
	.dock-fig { display: grid; font-size: 18px; font-weight: 700; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
	.dock-fig .hint { font-size: 11px; letter-spacing: 0; }

	/* pop-up contents */
	.how { margin-bottom: 8px; }
	.pick { list-style: none; margin: 0; padding: 0; }
	.prow { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 48px; padding: 0 8px; border: 0; border-radius: var(--r-md); background: none; color: var(--fg); font: inherit; font-size: 14px; text-align: left; cursor: pointer; }
	@media (hover: hover) { .prow:hover { background: var(--fill-hover); } }
	.prow input[type='checkbox'] { width: 18px; height: 18px; margin: 0; accent-color: var(--accent); flex: none; }
	.prow:not(.on) .pname { color: var(--dim-1); }
	.pname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.pv { font-family: var(--mono); font-size: 13px; font-weight: 700; color: var(--dim-1); min-width: 64px; text-align: right; }
	.vin { display: inline-flex; align-items: center; gap: 4px; height: 40px; padding: 0 10px; border-radius: var(--r-md); background: var(--surface); color: var(--dim-3); font-size: 13px; }
	.vin input::-webkit-inner-spin-button { appearance: none; }
	.vin input { appearance: textfield; width: 72px; border: 0; background: none; color: var(--fg); font-family: var(--mono); font-size: 16px; font-weight: 700; text-align: right; }
	.vin input:focus { outline: none; }
	.vin:focus-within { box-shadow: 0 0 0 2px var(--focus); }
	.gname { height: 40px; padding: 0 12px; border-radius: var(--r-lg); background: var(--surface); }
	.gname:focus { box-shadow: 0 0 0 2px var(--focus); }
	.groups { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 8px; }
	.grp { display: inline-flex; align-items: center; }
	.chip { height: 30px; padding: 0 12px; border: 0; border-radius: var(--r-pill); background: var(--chip); color: var(--fg); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
	@media (hover: hover) { .chip:hover { background: var(--accent-container); color: var(--accent-text); } }
	.field-l { display: grid; gap: 6px; color: var(--dim-1); font-size: 12px; margin-top: 4px; }
	.tot { display: flex; flex-wrap: wrap; gap: 8px; }
	.tot input { flex-basis: 140px; }
	.tot input, select, textarea { flex: 1 1 auto; min-width: 0; height: 40px; padding: 0 12px; border: 0; border-radius: var(--r-md); background: var(--surface); color: var(--fg); font: inherit; font-size: 14px; }
	.tot input { font-family: var(--mono); font-weight: 700; }
	textarea { width: 100%; height: auto; padding: 10px 12px; box-sizing: border-box; resize: vertical; font-family: var(--mono); font-size: 12px; line-height: 1.5; }
	.tot input:focus, select:focus, textarea:focus { outline: none; box-shadow: 0 0 0 2px var(--focus); }
	.mini { list-style: none; margin: 0; padding: 0; }
	.mini li.quiet { padding: 6px 0; color: var(--dim-1); }
	.mini li.total { font-weight: 700; }
	.clubbar { display: flex; align-items: center; gap: 8px; padding: 0 8px 8px; }
	.clubbar .hint { flex: 1; font-size: 13px; color: var(--dim-1); }
	.club { font-size: 11px; padding: 1px 6px; border-radius: 6px; background: var(--track); color: var(--dim-1); }
	.line.picked { outline: 2px solid var(--accent); outline-offset: -2px; }
	.mini li { display: flex; justify-content: space-between; gap: 12px; padding: 6px 0; border-top: 1px solid var(--sep); font-size: 13px; }
	.map { list-style: none; margin: 10px 0 0; padding: 0; display: grid; gap: 6px; }
	.map li { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.2fr); gap: 8px; align-items: center; font-size: 13px; }
	.mn { display: grid; }
	.warn { color: var(--debit); font-size: 12px; margin: 8px 0 0; }
	button:focus-visible { outline: 2px solid var(--focus); outline-offset: 2px; }
	@media (max-width: 899px) { .icon-btn { width: 44px; height: 44px; } .icon-btn.xs { width: 32px; height: 32px; } .srow { min-height: 48px; } .line { padding: 12px 8px; } }
	/* A narrow phone: the full name on its own line, the box under it. */
	@media (max-width: 479px) { .prow:has(.vin) { flex-wrap: wrap; padding-block: 6px; } .prow:has(.vin) .pname { flex-basis: calc(100% - 80px); } .vin { margin-left: 66px; } .vin input { width: 64px; } .prow:has(.vin) .pv { margin-left: auto; } }
	@media (hover: none) { .line:hover, .srow:hover, .person:hover { background: none; } .line:active, .srow:active, .person:active { background: var(--fill-pressed); } }
	@media (prefers-reduced-motion: reduce) { * { transition: none !important; } }
	.onlybar { display: flex; justify-content: flex-end; padding: 0 0 6px; }
	.fpart {
		display: grid; gap: 2px; margin-top: 8px; padding: 8px 12px; border-radius: var(--r-md); font-size: 13px;
		background: linear-gradient(90deg, color-mix(in srgb, var(--c) 30%, transparent) var(--pct), transparent var(--pct)), color-mix(in srgb, var(--c) 8%, transparent);
	}
	.fpart > div { display: flex; justify-content: space-between; gap: 12px; }
	.fpart .quiet { color: var(--dim-1); font-size: 12px; }
	.fpart .big { font-weight: 700; font-size: 14px; margin-top: 4px; }
	.acts :global(.b) { flex: 1; }
</style>