<script lang="ts">
	// The bill splitter for one payment, laid out like Cashew's Bill Splitter: a row of the people in the
	// split, the bill's lines with only the people who had each, and a summary. Choosing who had a line,
	// who is in the split, and importing from Cashew happen in pop-ups (lib/split/Sheet).
	// Same maths and saved detail as the widget's splitter (lib/split).
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { page } from '$app/state';
	import { pushState, goto } from '$app/navigation';
	import { untrack } from 'svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { press } from '#lib/motion.ts';
	import Sheet from '#lib/split/Sheet.svelte';
	import ShareSheet from '#lib/split/ShareSheet.svelte';
	import { billExtras, shareModel } from '#lib/split/share.ts';
	import * as S from '#lib/split/state.ts';
	import { matchPersonName, parseCashewSplit, personInitials, splitColor } from '#lib/split/maths.ts';

	const id = $derived(page.params.id ?? '');
	const t = $derived<any>(store.transactions.find((x: any) => x.id === id) ?? null);
	const receipt = $derived<any>(t ? (store.receiptByTxn[t.id] ?? null) : null);
	const paid = $derived(t ? Math.abs(Number(t.amount)) : 0);
	const lines = $derived(S.billLines(receipt, paid));
	const r = (n: number) => '₹' + M.formatGrouped(Number(n) || 0);

	let draft = $state<S.Draft>({ people: [], items: [], overrides: {} });
	let loadedFor = '';
	let baseJson = '';
	// The bill has not arrived yet: saving now would store the single "Whole bill" line over an itemised split.
	const waitingBill = $derived(!!t && !receipt && Number(t.bills ?? t.billCount ?? 0) > 0);
	$effect(() => {
		const key = (t?.id ?? '') + '|' + lines.map((l) => l.line).join(',');
		// A refresh of the same payment never replaces what is being typed.
		const typing = untrack(() => !!loadedFor && loadedFor.split('|')[0] === (t?.id ?? '') && JSON.stringify(draft) !== baseJson);
		if (t && key !== loadedFor && !typing) {
			loadedFor = key;
			draft = S.load(t.split, lines);
			baseJson = JSON.stringify(draft);
			// Amounts worked out from the saved split, not typed here: changing who had what frees them.
			const typedTotals = !!t.split?.detail && !t.split.detail.derived;
			held = !typedTotals && Object.keys(draft.overrides).length ? { items: ticks(draft), overrides: JSON.stringify(draft.overrides) } : null;
		}
	});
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
	const res = $derived<any>(t && draft.items.length ? S.work(draft, lines, paid) : null);
	// the rows shown and ticked: the lines, each club of lines as one
	const rws = $derived(S.rows(draft, lines));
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
		const w = (p: string) => (tk.mode === 'even' ? 1 : Math.max(0, Number(tk.values[p]) || 0));
		const tot = tk.people.reduce((a, p) => a + w(p), 0);
		return tot > 0 ? (l.amount * w(n)) / tot : 0;
	}
	function setLine(i: number, people: string[]) {
		draft = { ...draft, items: draft.items.map((x, k) => (k === i ? { ...x, people: [...people], mode: 'even' as S.Mode, values: {} } : x)) };
	}

	// A person picked in the top row lights up their lines.
	let focusP = $state<string | null>(null);

	// ---- pop-ups
	let sheet = $state<'' | 'people' | 'line' | 'import' | 'person' | 'share'>(page.url.searchParams.get('import') === '1' ? 'import' : '');
	let lineIx = $state(0);
	let personSel = $state('');
	// Only the picked person's lines, with their tax part and what share of the payment it is.
	let onlyFocus = $state(false);
	// Each pop-up is one history step: the phone's Back (button or gesture) closes it, not the page.
	let pushed = false;
	function open(name: typeof sheet) {
		menu = false;
		if (!pushed) { pushState('', { sheet: name }); pushed = true; }
		sheet = name;
	}
	const openLine = (i: number) => { lineIx = i; open('line'); };
	const openPerson = (n: string) => { personSel = n; open('person'); };
	function close() {
		if (pushed) history.back();
		else sheet = '';
	}
	$effect(() => {
		const inHistory = !!(page.state as any).sheet; // read first, so the effect follows page.state
		if (pushed && !inHistory) { pushed = false; sheet = ''; }
	});

	// ---- people
	let query = $state('');
	let hi = $state(0);
	const known = $derived([...store.people].sort((a: any, b: any) => (b.count || 0) - (a.count || 0) || String(b.lastDate).localeCompare(String(a.lastDate))));
	const hits = $derived.by(() => {
		const q = query.trim().toLowerCase();
		return (q ? known.filter((p: any) => p.name.toLowerCase().includes(q)) : known).slice(0, 30);
	});
	const isNew = $derived(query.trim() !== '' && !store.people.some((p: any) => p.name.toLowerCase() === query.trim().toLowerCase()));
	function togglePerson(name: string) {
		if (draft.people.includes(name)) draft = S.removePerson(draft, name);
		else {
			const n = store.addPerson(name);
			if (n) draft = S.addPerson(draft, n);
		}
	}
	function addNew() {
		const n = store.addPerson(query);
		if (n) draft = S.addPerson(draft, n);
		query = '';
	}
	function onKey(e: KeyboardEvent) {
		const max = hits.length - (isNew ? 0 : 1);
		if (e.key === 'ArrowDown') { e.preventDefault(); hi = Math.min(max, hi + 1); }
		else if (e.key === 'ArrowUp') { e.preventDefault(); hi = Math.max(0, hi - 1); }
		else if (e.key === 'Enter') {
			e.preventDefault();
			if (isNew && hi === 0) addNew();
			else {
				const h = hits[isNew ? hi - 1 : hi];
				if (h) togglePerson(h.name);
				query = '';
			}
		}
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
		for (const p of out.draft.people) store.addPerson(p);
		draft = out.draft;
		importNote = `Imported. ${out.matched} of ${lines.length} lines matched` + (out.unmatched.length ? `; not on the bill: ${out.unmatched.join(', ')}` : '') + '.';
		close();
	}

	// ---- save
	const payload = $derived(t && draft.items.length ? S.savePayload(draft, lines, paid) : null);
	function save() {
		if (!t || !payload || waitingBill) return;
		if ('unsplit' in payload) store.unsplitTxn(t.id);
		else store.splitTxn(t.id, payload.people, payload.detail);
		goBack();
	}
	// Back to where the user came from; a direct link goes to the transactions page, not out of the app.
	function goBack() {
		if (history.length > 1 && document.referrer.startsWith(location.origin)) history.back();
		else goto('/transactions');
	}
	let armRemove = $state(false);
	function remove() {
		if (!armRemove) { armRemove = true; setTimeout(() => (armRemove = false), 3000); return; }
		store.unsplitTxn(t.id);
		goBack();
	}
	let menu = $state(false);
	// the ⋯ menu closes on a tap anywhere else, and on Esc
	$effect(() => {
		if (!menu) return;
		const off = (e: Event) => { if (!(e.target as HTMLElement).closest('.menu-wrap')) menu = false; };
		const esc = (e: KeyboardEvent) => { if (e.key === 'Escape') menu = false; };
		setTimeout(() => window.addEventListener('pointerdown', off));
		window.addEventListener('keydown', esc);
		return () => { window.removeEventListener('pointerdown', off); window.removeEventListener('keydown', esc); };
	});
	const MODES: [S.Mode, string][] = [['even', 'Even'], ['percent', '%'], ['amount', '₹'], ['shares', 'Shares']];
	const curLine = $derived(rws[lineIx]);
	// Sharing uses the saved split (what friends will be asked for), not unsaved edits.
	const sm = $derived(t?.split ? shareModel(M.transactionDisplayName(t, store.merchantNames), M.formatFullDate(t.date), t.split, receipt) : null);
	let shareWho = $state('');
	const curTick = $derived(draft.items[lineIx]);
	function backLink(e: MouseEvent) {
		if (e.metaKey || e.ctrlKey || e.button) return;
		e.preventDefault();
		goBack();
	}
</script>

<svelte:head><title>Split · pennywise</title></svelte:head>

{#snippet avatars(list: string[], max: number)}
	<span class="stack">
		{#each list.slice(0, list.length > max ? max - 1 : max) as n (n)}<span class="av sm" style="--c:{color(n)}" title={n}>{ini(n)}</span>{/each}
		{#if list.length > max}<span class="av sm more">+{list.length - max + 1}</span>{/if}
	</span>
{/snippet}

<main class="page" class:wide={store.wide}>
	{#if !t}
		<p class="empty">{store.snap ? 'This payment is not in the list.' : 'Loading…'} <a href="/transactions">All payments</a></p>
	{:else}
		<header class="top">
			<a class="icon-btn" href="/transactions" onclick={backLink} aria-label="Back"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M15 5l-7 7 7 7" /></svg></a>
			<div class="ttl">
				<h1>{M.transactionDisplayName(t, store.merchantNames)}</h1>
				<p class="meta">{t.split ? 'Edit split' : 'Split with friends'} · {M.formatFullDate(t.date)}</p>
			</div>
			<span class="fig">{r(paid)}</span>
			<div class="menu-wrap">
				<button class="icon-btn" aria-label="More" aria-expanded={menu} onclick={() => (menu = !menu)}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 6h.01M12 12h.01M12 18h.01" /></svg></button>
				{#if menu}
					<div class="menu" role="menu">
						{#if sm}<button role="menuitem" onclick={() => { shareWho = ''; open('share'); }}>Share the split</button>{/if}
						<button role="menuitem" onclick={() => open('import')}>Import from Cashew</button>
						<button role="menuitem" onclick={() => { menu = false; draft = S.setAll(draft, 'everyone'); }}>Share every line with everyone</button>
						<button role="menuitem" onclick={() => { menu = false; draft = S.setAll(draft, 'mine'); }}>Make every line mine</button>
						{#if draft.people.length}<button role="menuitem" onclick={() => { menu = false; draft = S.setIncludeMe(draft, !S.includesMe(draft)); }}>{S.includesMe(draft) ? 'Leave me out (split without me)' : 'Include me again'}</button>{/if}
						{#if Object.keys(draft.overrides).length}<button role="menuitem" onclick={() => { menu = false; draft = S.resetOverrides(draft); }}>Reset typed totals</button>{/if}
						{#if t.split && !paidBack.length}<button role="menuitem" class="danger" onclick={remove}>{armRemove ? 'Click again to remove' : 'Remove split'}</button>{/if}
					</div>
				{/if}
			</div>
		</header>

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
		{#if paidBack.length}<p class="note" role="status">{paidBack.join(', ')} already paid back. To change this split, first tap Undo next to {paidBack.length > 1 ? 'their names' : 'that name'} on the payment.</p>{/if}
		{#if importNote}<p class="note">{importNote}</p>{/if}

		<div class="grid">
			<section class="card" aria-label="Bill lines">
				{#if lines.length > 1}
					<div class="clubbar">
						<span class="hint">{clubbing ? `Tap the lines to club (${clubPick.length} picked)` : (draft.clubs?.length ? `${draft.clubs.length} club${draft.clubs.length > 1 ? 's' : ''} · split as one line` : 'Split some lines as one?')}</span>
						{#if clubbing}<button class="btn" onclick={() => { clubbing = false; clubPick = []; }}>Cancel</button>{/if}
						<button class="btn" disabled={clubbing && clubPick.length < 2} onclick={() => (clubbing ? doClub() : (clubbing = true))}>{clubbing ? `Club ${clubPick.length}` : 'Club items'}</button>
					</div>
				{/if}
				{#if focusP}
					<div class="onlybar"><button class="btn" class:on={onlyFocus} aria-pressed={onlyFocus} onclick={() => (onlyFocus = !onlyFocus)}>Only {focusP === 'You' ? 'mine' : focusP.split(' ')[0]}</button></div>
				{/if}
				<ul class="lines">
					{#each rws as l, i (l.line)}
						{@const tk = draft.items[i]}
						{#if tk && !(onlyFocus && focusP && !tk.people.includes(focusP))}
							{@const mine = focusP ? lineShare(tk, l, focusP) : 0}
							<li class:off={focusP && !tk.people.includes(focusP)} class:bad={res?.lineErrors?.[l.line]}>
								<button class="line" class:picked={clubbing && clubPick.includes(l.line as number)} onclick={() => (clubbing ? pickLine(l) : openLine(i))}>
									<span class="ln">{#if clubbing && !l.members}{clubPick.includes(l.line as number) ? '☑ ' : '☐ '}{/if}{#if l.members}<span class="club">club</span> {/if}{l.description}{#if l.qty && l.qty !== 1}<span class="q"> × {l.qty}</span>{/if}</span>
									<span class="la">{#if focusP && mine > 0}<b>{r(mine)}</b><span class="of">&nbsp;of&nbsp;</span>{/if}{r(l.amount)}</span>
									<span class="lw">
										{#if tk.people.length === 0 || (tk.people.length === 1 && tk.people[0] === 'You')}<span class="yours">Yours</span>
										{:else}{@render avatars(tk.people, 5)}{#if tk.people.length > 1}<span class="mode">{tk.mode === 'even' ? 'even' : tk.mode === 'percent' ? 'by %' : tk.mode === 'amount' ? 'by ₹' : 'by shares'}</span>{/if}{/if}
									</span>
									{#if tk.people.length > 1}
										<span class="bar" aria-hidden="true">{#each tk.people as p (p)}{@const v = lineShare(tk, l, p)}{#if v > 0}<span class:lit={focusP === p} class:fade={focusP && focusP !== p} style="flex:{v};background:{color(p)}"></span>{/if}{/each}</span>
									{/if}
								</button>
							</li>
						{/if}
					{/each}
					{#if res && Math.abs(res.extras) >= 0.01}
						<li class="quiet"><span>Tax and charges <span class="hint">· split by {res.sharing.length}</span></span><span class="la">{r(res.extras)}</span></li>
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

			<aside class="card summary" aria-label="Summary">
				<h2>Summary</h2>
				{#if res}
					<ul class="sum-list">
						{#each order as n (n)}
							{@const sv = saved[n]}
							<li class:on={focusP === n}>
								<button class="srow" onclick={() => (n === 'You' ? (focusP = focusP === n ? null : n) : openPerson(n))}>
									<span class="av" style="--c:{color(n)}">{ini(n)}</span>
									<span class="sn">{n === 'You' ? 'You' : n}
										<span class="hint">{n === 'You' ? 'my spend' : sv?.settled ? 'paid back ✓' : sv ? 'owes' : 'new'}{draft.overrides[n] !== undefined ? ' · fixed' : ''}</span>
									</span>
									<span class="sa" class:ok={sv?.settled}>{r(totalOf(n))}</span>
								</button>
							</li>
						{/each}
					</ul>
					<p class="check" class:bad={!res.ok} role="status">{res.ok ? `Adds up to ${r(res.total)}` : `More than the ${r(paid)} paid`}</p>
					{#if store.wide}
						<div class="acts">
							<button class="btn" use:press onclick={() => history.back()}>Cancel</button>
							<button class="btn primary" use:press disabled={!payload || waitingBill || paidBack.length > 0} onclick={save}>Save split</button>
						</div>
					{/if}
				{/if}
			</aside>
		</div>

		{#if res && !store.wide}
			<div class="dock">
				<span class="dock-fig"><span class="hint">Mine</span>{r(res.mine)}</span>
				<button class="btn primary" disabled={!payload || waitingBill || paidBack.length > 0} onclick={save}>Save split</button>
			</div>
		{/if}

		<!-- pop-ups -->
		{#if sheet === 'line' && curLine && curTick}
			<Sheet title={curLine.description} sub="{r(curLine.amount)}{curLine.qty && curLine.qty !== 1 ? ' · ' + curLine.qty + ' × ' + r(curLine.rate ?? 0) : ''}" onclose={close}>
				<div class="seg" role="group" aria-label="How it is shared">
					{#each MODES as [m, label] (m)}<button class:on={curTick.mode === m} aria-pressed={curTick.mode === m} onclick={() => (draft = S.setMode(draft, curLine.line, curLine.amount, m))}>{label}</button>{/each}
				</div>
				<ul class="pick">
					{#each order as p (p)}
						{@const on = curTick.people.includes(p)}
						<li>
							<label class="prow" class:on>
								<input type="checkbox" checked={on} onchange={() => (draft = S.toggle(draft, curLine.line, p))} />
								<span class="av" style="--c:{on ? color(p) : 'var(--track)'}">{ini(p)}</span>
								<span class="pname">{p === 'You' ? 'You' : p}</span>
								{#if on && curTick.mode !== 'even' && curTick.people.length > 1}
									<span class="vin"><input type="number" inputmode="decimal" min="0" step="any" value={curTick.values[p] ?? 0} onclick={(e) => e.preventDefault()} oninput={(e) => (draft = S.setValue(draft, curLine.line, p, Number(e.currentTarget.value)))} aria-label={p} /><span>{curTick.mode === 'percent' ? '%' : curTick.mode === 'shares' ? '×' : '₹'}</span></span>
								{/if}
								<span class="pv">{on && !(curTick.mode === 'amount' && curTick.people.length > 1) ? r(lineShare(curTick, curLine, p)) : ''}</span>
							</label>
						</li>
					{/each}
				</ul>
				{#if res?.lineErrors?.[curLine.line]}<p class="warn">{r(res.lineErrors[curLine.line])} of this line is not given to anyone.</p>{/if}
				{#snippet foot()}
					<button class="btn" onclick={() => setLine(lineIx, order)}>Everyone</button>
					<button class="btn" onclick={() => setLine(lineIx, ['You'])}>Only me</button>
					<span class="grow"></span>
					{#if curLine?.members}<button class="btn" onclick={() => { draft = S.unclub(draft, lines, curLine.line as string); close(); }}>Unclub</button>{/if}
					{#if lineIx < rws.length - 1}<button class="btn" onclick={() => (lineIx += 1)}>Next</button>{/if}
					<button class="btn primary" onclick={close}>Done</button>
				{/snippet}
			</Sheet>
		{/if}

		{#if sheet === 'people'}
			<Sheet title="People" sub="{order.length} in this split" onclose={close}>
				<div class="search">
					<svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6" /><path d="M20 20l-4.5-4.5" /></svg>
					<input placeholder="Search or add a name" bind:value={query} onkeydown={onKey} oninput={() => (hi = 0)} aria-label="Search people" />
				</div>
				{#if store.groups.length && !query.trim()}
					<div class="groups">
						{#each store.groups as g (g.name)}
							<span class="grp"><button class="chip" onclick={() => useGroup(g)} title={g.members.join(', ')}>{g.name} <span class="hint">{g.members.length}</span></button><button class="icon-btn xs" class:armed={armGroup === g.name} aria-label="Delete group {g.name}" title={armGroup === g.name ? 'Click again to delete' : 'Delete group'} onclick={() => delGroup(g.name)}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg></button></span>
						{/each}
					</div>
				{/if}
				<ul class="pick">
					{#if isNew}<li><button class="prow new" class:hi={hi === 0} onclick={addNew}><span class="av plus"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg></span>Add “{query.trim()}”</button></li>{/if}
					{#if !query.trim()}
						{#each draft.people.filter((n) => !known.some((k: any) => k.name === n)) as n (n)}
							<li><label class="prow on"><input type="checkbox" checked onchange={() => togglePerson(n)} /><span class="av" style="--c:{color(n)}">{ini(n)}</span><span class="pname">{n}</span></label></li>
						{/each}
					{/if}
					{#each hits as p, i (p.name)}
						{@const on = draft.people.includes(p.name)}
						<li><label class="prow" class:on class:hi={hi === (isNew ? i + 1 : i)}><input type="checkbox" checked={on} onchange={() => togglePerson(p.name)} /><span class="av" style="--c:{on ? color(p.name) : 'var(--track)'}">{ini(p.name)}</span><span class="pname">{p.name}</span>{#if p.count}<span class="hint">{p.count}×</span>{/if}</label></li>
					{/each}
				</ul>
				{#snippet foot()}
					{#if draft.people.length > 1}
						<input class="gname" placeholder="Save these {draft.people.length} as…" bind:value={groupName} aria-label="Group name" />
						<button class="btn" disabled={!groupName.trim()} onclick={() => { store.saveGroup(groupName, draft.people); groupName = ''; }}>Save group</button>
					{:else}<span class="grow"></span>{/if}
					<button class="btn primary" onclick={close}>Done</button>
				{/snippet}
			</Sheet>
		{/if}

		{#if sheet === 'person' && personSel}
			{@const sv = saved[personSel]}
			<Sheet title={personSel} sub={sv ? (sv.settled ? 'Paid back' : 'Owes ' + r(sv.share)) : 'Not saved yet'} onclose={close}>
				<label class="field-l">Total
					<span class="tot">
						<input inputmode="decimal" value={totalOf(personSel)} onchange={(e) => typed(personSel, e.currentTarget.value)} aria-label="Total" />
						{#if draft.overrides[personSel] !== undefined}<button class="btn" onclick={() => (draft = S.setOverride(draft, personSel, null))}>Use the lines</button>{/if}
					</span>
				</label>
				<p class="hint">Typing a total fixes it; the rest is spread over the others.</p>
				<h3>Lines</h3>
				{@const bd = S.breakdown(draft, lines, paid, personSel, extraLines)}
				{@const names = Object.fromEntries(rws.map((x) => [x.line, x.description]))}
				<ul class="mini">
					{#each bd.lines as l (l.line)}<li><span>{names[l.line] ?? 'Item'}{#if l.of > l.amount + 0.005}<span class="hint"> · of {r(l.of)}</span>{/if}</span><span class="la">{r(l.amount)}</span></li>{/each}
					{#each bd.extras as x (x.label)}<li class="quiet"><span>{x.label}</span><span class="la">{r(x.amount)}</span></li>{/each}
					{#if Math.abs(bd.adjust) >= 0.01}<li class="quiet"><span>Typed total / rounding</span><span class="la">{r(bd.adjust)}</span></li>{/if}
					<li class="total"><span>Total</span><span class="la">{r(bd.total)}</span></li>
				</ul>
				{#snippet foot()}
					<button class="btn danger" onclick={() => { draft = S.removePerson(draft, personSel); close(); }}>Remove</button>
					{#if sm && sv}<button class="btn" onclick={() => { shareWho = personSel; sheet = 'share'; }}>Share</button>{/if}
					<span class="grow"></span>
					{#if sv}
						{#if sv.settled}<button class="btn" onclick={() => store.unsettleSplit(t.id, personSel)}>Undo paid back</button>
						{:else}{@const c = creditFor(sv.share)}<button class="btn primary" onclick={() => { store.settleSplit(t.id, personSel, c?.id ?? ''); close(); }}>Paid back{c ? ' · ' + M.formatShortDate(c.date) : ' in cash'}</button>{/if}
					{:else}<button class="btn primary" onclick={close}>Done</button>{/if}
				{/snippet}
			</Sheet>
		{/if}

		{#if sheet === 'share' && sm}<ShareSheet m={sm} person={shareWho} onclose={close} />{/if}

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
					<button class="btn" onclick={close}>Cancel</button>
					<button class="btn primary" disabled={!parsed} onclick={doImport}>Import{parsed ? ' ' + parsed.people.length + ' people' : ''}</button>
				{/snippet}
			</Sheet>
		{/if}
	{/if}
</main>

<style>
	.page.wide { padding-right: 28px; box-sizing: border-box; }
	.page:not(.wide) { padding: 0 12px 110px; box-sizing: border-box; max-width: 560px; margin: 0 auto; }
	.empty { color: var(--dim-2); padding: 24px 0; }
	button, label, input { touch-action: manipulation; -webkit-tap-highlight-color: transparent; }
	svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; stroke-linejoin: round; }

	.top { display: flex; align-items: center; gap: 12px; padding-top: 16px; }
	.ttl { flex: 1; min-width: 0; }
	h1 { margin: 0; font-size: 20px; font-weight: 700; line-height: 1.25; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.meta { margin: 2px 0 0; color: var(--dim-2); font-size: 12px; }
	.fig { font-size: 20px; font-weight: 700; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
	.icon-btn { display: grid; place-items: center; width: 36px; height: 36px; padding: 0; border: 0; border-radius: var(--r-md); background: var(--chip); color: var(--fg); cursor: pointer; transition: background 120ms; }
	.icon-btn:hover { background: var(--chip-hover); }
	.icon-btn.xs { width: 22px; height: 22px; background: none; color: var(--dim-3); }
	.icon-btn.xs svg { width: 13px; height: 13px; }
	.icon-btn.armed { color: var(--debit); background: var(--debit-container); }
	.menu-wrap { position: relative; }
	.menu { position: absolute; right: 0; top: 42px; z-index: 30; display: grid; min-width: 230px; padding: 6px; border-radius: var(--r-lg); background: var(--raised); box-shadow: 0 12px 40px rgb(0 0 0 / .45), 0 2px 8px rgb(0 0 0 / .3); }
	.menu button { height: 36px; padding: 0 12px; border: 0; border-radius: var(--r-md); background: none; color: var(--fg); font: inherit; font-size: 13px; text-align: left; cursor: pointer; }
	.menu button:hover { background: var(--fill-hover); }
	.danger { color: var(--debit) !important; }

	/* the people row */
	.people { display: flex; gap: 4px; overflow-x: auto; margin: 16px -4px 0; padding: 2px 4px 6px; scrollbar-width: none; }
	.people::-webkit-scrollbar { display: none; }
	.person { flex: none; display: grid; justify-items: center; gap: 3px; width: 68px; padding: 6px 2px; border: 0; border-radius: var(--r-lg); background: none; color: var(--fg); font: inherit; cursor: pointer; transition: background 120ms, opacity 180ms; }
	.person:hover { background: var(--fill-hover); }
	.person.on { background: var(--row-selected); }
	.person.dim { opacity: .45; }
	.pn { max-width: 64px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; font-weight: 600; }
	.pt { font-family: var(--mono); font-size: 11px; font-weight: 700; color: var(--dim-2); font-variant-numeric: tabular-nums; }
	.person.add .pn { color: var(--dim-2); font-weight: 400; }
	.note { margin: 4px 0 0; color: var(--dim-2); font-size: 12px; }

	.av { display: inline-grid; place-items: center; flex: none; width: 24px; height: 24px; border-radius: 50%; background: var(--c); color: #111; font-size: 10px; font-weight: 800; letter-spacing: -.02em; }
	.av.lg { width: 44px; height: 44px; font-size: 14px; transition: transform 120ms; }
	.person:hover .av.lg { transform: scale(1.05); }
	.person.on .av.lg { box-shadow: 0 0 0 2px var(--bg), 0 0 0 4px var(--c); }
	.av.plus { background: var(--chip); color: var(--dim-1); }
	.stack { display: inline-flex; }
	.av.sm { width: 20px; height: 20px; font-size: 10px; box-shadow: 0 0 0 2px var(--surface); }
	.av.sm + .av.sm { margin-left: -6px; }
	.av.more { background: var(--raised); color: var(--dim-1); width: auto; min-width: 20px; padding: 0 5px; border-radius: var(--r-md); }

	.grid { display: grid; gap: 12px; margin-top: 8px; }
	.wide .grid { grid-template-columns: minmax(0, 1fr) 320px; align-items: start; }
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
	.line:hover { background: var(--fill-hover); }
	.bad .line { box-shadow: inset 2px 0 0 var(--debit); }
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
	.srow:hover { background: var(--fill-hover); }
	.sum-list li.on .srow { background: var(--row-selected); }
	.sn { display: grid; min-width: 0; font-size: 13px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.sn .hint { font-size: 11px; }
	.sa { font-family: var(--mono); font-size: 13px; font-weight: 700; font-variant-numeric: tabular-nums; }
	.sa.ok { color: var(--credit); }
	.check { display: flex; align-items: center; gap: 6px; margin: 10px 6px 0; font-size: 12px; color: var(--credit); }
	.check::before { content: ''; width: 6px; height: 6px; border-radius: 50%; background: currentColor; }
	.check.bad { color: var(--debit); }
	.acts { display: flex; gap: 8px; margin-top: 12px; }
	.acts .btn { flex: 1; }

	.btn { height: 40px; padding: 0 16px; border: 0; border-radius: var(--r-lg); background: var(--chip); color: var(--fg); font: inherit; font-size: 13px; font-weight: 700; cursor: pointer; white-space: nowrap; transition: background 120ms, transform 120ms; }
	.btn:hover:not(:disabled) { background: var(--chip-hover); }
	.btn:active:not(:disabled) { transform: scale(.98); }
	.btn:disabled { opacity: .4; cursor: not-allowed; }
	.btn.primary { background: var(--accent-container); color: var(--accent-text); }
	.btn.primary:hover:not(:disabled) { background: var(--chip-active-hover, var(--accent-container)); }
	.grow { flex: 1; }

	.dock { position: fixed; z-index: 20; left: 12px; right: 12px; bottom: calc(68px + env(safe-area-inset-bottom)); max-width: 536px; margin: 0 auto; display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 8px 8px 16px; border-radius: var(--r-lg); background: var(--raised); box-shadow: 0 12px 40px rgb(0 0 0 / .45), 0 2px 8px rgb(0 0 0 / .3); }
	.dock-fig { display: grid; font-size: 18px; font-weight: 700; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
	.dock-fig .hint { font-size: 11px; letter-spacing: 0; }

	/* pop-up contents */
	.seg { display: flex; padding: 2px; margin-bottom: 8px; border-radius: var(--r-md); background: var(--chip); }
	.seg button { flex: 1; height: 32px; border: 0; border-radius: var(--r-sm); background: none; color: var(--dim-1); font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
	.seg button.on { background: var(--surface); color: var(--fg); box-shadow: 0 1px 2px rgb(0 0 0 / .25); }
	.pick { list-style: none; margin: 0; padding: 0; }
	.prow { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 48px; padding: 0 8px; border: 0; border-radius: var(--r-md); background: none; color: var(--fg); font: inherit; font-size: 14px; text-align: left; cursor: pointer; }
	.prow:hover, .prow.hi { background: var(--fill-hover); }
	.prow input[type='checkbox'] { width: 18px; height: 18px; margin: 0; accent-color: var(--accent); flex: none; }
	.prow:not(.on) .pname { color: var(--dim-1); }
	.pname { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.prow.new { color: var(--accent-text); }
	.pv { font-family: var(--mono); font-size: 13px; font-weight: 700; color: var(--dim-1); min-width: 64px; text-align: right; }
	.vin { display: inline-flex; align-items: center; gap: 4px; height: 32px; padding: 0 8px; border-radius: var(--r-md); background: var(--surface); color: var(--dim-3); font-size: 12px; }
	.vin input { width: 56px; border: 0; background: none; color: var(--fg); font-family: var(--mono); font-size: 13px; font-weight: 700; text-align: right; }
	.vin input:focus { outline: none; }
	.vin:focus-within { box-shadow: 0 0 0 2px var(--focus); }
	.search { display: flex; align-items: center; gap: 8px; height: 42px; padding: 0 12px; margin-bottom: 8px; border-radius: var(--r-pill); background: var(--surface); color: var(--dim-3); }
	.search:focus-within { box-shadow: 0 0 0 2px var(--focus); }
	.search input, .gname { flex: 1; min-width: 0; border: 0; background: none; color: var(--fg); font: inherit; font-size: 14px; }
	.search input:focus, .gname:focus { outline: none; }
	.gname { height: 40px; padding: 0 12px; border-radius: var(--r-lg); background: var(--surface); }
	.gname:focus { box-shadow: 0 0 0 2px var(--focus); }
	.groups { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 8px; }
	.grp { display: inline-flex; align-items: center; }
	.chip { height: 30px; padding: 0 12px; border: 0; border-radius: var(--r-pill); background: var(--chip); color: var(--fg); font: inherit; font-size: 12px; font-weight: 600; cursor: pointer; }
	.chip:hover { background: var(--accent-container); color: var(--accent-text); }
	.field-l { display: grid; gap: 6px; color: var(--dim-1); font-size: 12px; margin-top: 4px; }
	.tot { display: flex; gap: 8px; }
	.tot input, select, textarea { flex: 1; min-width: 0; height: 40px; padding: 0 12px; border: 0; border-radius: var(--r-md); background: var(--surface); color: var(--fg); font: inherit; font-size: 14px; }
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
	@media (max-width: 899px) { .btn { height: 44px; } .icon-btn { width: 44px; height: 44px; } .icon-btn.xs { width: 32px; height: 32px; } .srow { min-height: 48px; } .line { padding: 12px 8px; } .menu button { height: 44px; } }
	@media (hover: none) { .line:hover, .srow:hover, .person:hover { background: none; } .line:active, .srow:active, .person:active { background: var(--fill-pressed); } }
	@media (prefers-reduced-motion: reduce) { * { transition: none !important; } }
	.onlybar { display: flex; justify-content: flex-end; padding: 0 0 6px; }
	.onlybar .btn.on { background: var(--accent-container); color: var(--accent-text); }
	.fpart {
		display: grid; gap: 2px; margin-top: 8px; padding: 8px 12px; border-radius: var(--r-md); font-size: 13px;
		background: linear-gradient(90deg, color-mix(in srgb, var(--c) 30%, transparent) var(--pct), transparent var(--pct)), color-mix(in srgb, var(--c) 8%, transparent);
	}
	.fpart > div { display: flex; justify-content: space-between; gap: 12px; }
	.fpart .quiet { color: var(--dim-1); font-size: 12px; }
	.fpart .big { font-weight: 700; font-size: 14px; margin-top: 4px; }
</style>