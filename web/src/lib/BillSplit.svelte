<!-- The bill and its split on one dark slip, in place (no pop-up), like the
     widget's bill splitter: people on top, a toggle avatar per person on each
     line, Even · % · ₹ · Shares with steppers, tax and charges shared by
     everyone, tear-off stubs where any amount can be typed, Share, saved
     groups and an import of Cashew's Bill Splitter summary. The maths is
     split/maths.ts (the same as Pennywise 1 and the widget). -->
<script lang="ts">
	import { api, message } from './api.ts';
	import type { Bill } from './bills.ts';
	import { photoUrl } from './bills.ts';
	import { dayLabel } from './dates.ts';
	import { buzz } from './haptics.ts';
	import { run, toast } from './ledger.svelte.ts';
	import { inr } from './money.ts';
	import type { Split, SplitShare } from './SplitBlock.svelte';
	import Stepper from './split/Stepper.svelte';
	import {
		balanceLine,
		cashewSplitToDetail,
		convertLine,
		lineRest,
		lineShares,
		parseCashewSplit,
		personInitials,
		splitColor,
		splitShares
	} from './split/maths.ts';

	let {
		bill,
		split,
		txnId,
		paidMinor,
		onphoto
	}: { bill: Bill | null; split: Split | null; txnId: string; paidMinor: number; onphoto: () => void } = $props();

	type Tick = { line: number; people: string[]; mode: string; values: Record<string, number>; locked?: string[] };
	type Group = { name: string; members: string[] };
	const MODES: [string, string][] = [
		['even', 'Even'],
		['percent', '%'],
		['amount', '₹'],
		['shares', 'Shares']
	];

	const paid = $derived(paidMinor / 100);
	const lines = $derived.by(() => {
		const its = (bill?.details?.items ?? [])
			.map((it, i) => ({ line: i + 1, amount: Number(it.amount) || 0, description: (it.qty && it.qty > 1 ? `${it.qty} × ` : '') + (it.description ?? `Line ${i + 1}`) }))
			.filter((x) => x.amount > 0);
		return its.length ? its : [{ line: 0, amount: paid, description: 'The whole payment' }];
	});
	const extras = $derived.by(() => {
		const out: { label: string; amount: number }[] = [];
		if (!bill) return out;
		if (bill.tax_minor) out.push({ label: 'GST', amount: bill.tax_minor / 100 });
		for (const f of bill.details?.fees ?? []) out.push({ label: f.label ?? 'Charge', amount: Number(f.amount) || 0 });
		if (bill.details?.discount) out.push({ label: 'Discount', amount: -Number(bill.details.discount) });
		if (bill.details?.round_off) out.push({ label: 'Round off', amount: Number(bill.details.round_off) });
		return out;
	});

	// ---- editing state
	let editing = $state(false);
	let people = $state<string[]>([]);
	let ticks = $state<Tick[]>([]);
	let overrides = $state<Record<string, string>>({});
	let openLine = $state<number | null>(null);
	let known = $state<string[]>([]);
	let groups = $state<Group[]>([]);
	let armed = $state('');
	let typed = $state('');
	let busy = $state(false);
	let error = $state('');
	let importing = $state(false);
	let importText = $state('');
	let importMe = $state('');

	const everyone = $derived(['You', ...people]);
	function tickOf(line: number): Tick {
		return ticks.find((t) => t.line === line) ?? { line, people: [...everyone], mode: 'even', values: {} };
	}
	const detail = $derived({
		people,
		items: lines.map((l) => tickOf(l.line)),
		overrides: Object.fromEntries(Object.entries(overrides).filter(([, v]) => v.trim() !== '').map(([k, v]) => [k, Number(v.replace(/[,₹\s]/g, ''))]))
	});
	type Result = { shares: Record<string, number>; mine: number; ok: boolean; computed: Record<string, number>; extras: number; extraEach: number; sharing: string[] };
	const result = $derived(splitShares(lines, detail, paid) as Result);

	// ---- what is saved, for looking
	const saved = $derived(split?.detail ?? null);
	const savedOrder = $derived(['You', ...(saved?.people ?? split?.shares.map((s) => s.name) ?? [])]);
	const color = (n: string) => splitColor(n, editing ? everyone : savedOrder);

	async function start() {
		buzz('tap');
		error = '';
		const d = split?.detail;
		people = d?.people ?? split?.shares.map((s) => s.name) ?? [];
		ticks = d?.items ?? [];
		overrides = Object.fromEntries(Object.entries(d?.overrides ?? {}).map(([k, v]) => [k, String(v)]));
		if (split && !d) overrides = Object.fromEntries(split.shares.map((s) => [s.name, String(s.amount_minor / 100)]));
		editing = true;
		try {
			const [p, s] = await Promise.all([api<{ people: { name: string }[]; names?: string[] }>('/views/people', { quiet: true }), api('/views/settings', { quiet: true })]);
			// People already split with first, then the names from bank payments.
			const seen = new Set<string>();
			known = [...p.people.map((x) => x.name), ...(p.names ?? [])].filter((n) => {
				const k = n.toLowerCase();
				if (seen.has(k)) return false;
				seen.add(k);
				return true;
			});
			groups = Array.isArray(s.settings?.['split.groups']) ? s.settings['split.groups'] : [];
		} catch {
			known = [];
		}
	}
	function addPerson(name: string) {
		const n = name.trim().replace(/\s+/g, ' ');
		typed = '';
		if (!n || /^(you|me)$/i.test(n) || people.some((p) => p.toLowerCase() === n.toLowerCase())) return;
		buzz('tap');
		people = [...people, n];
		ticks = ticks.map((t) => ({ ...t, people: [...t.people, n] }));
	}
	function dropPerson(n: string) {
		buzz('tap');
		people = people.filter((p) => p !== n);
		ticks = ticks.map((t) => ({ ...t, people: t.people.filter((p) => p !== n) }));
		const { [n]: _, ...rest } = overrides;
		overrides = rest;
	}
	function setTick(t: Tick) {
		ticks = [...ticks.filter((x) => x.line !== t.line), t];
	}
	function toggle(line: number, n: string) {
		buzz('tap');
		const t = tickOf(line);
		const has = t.people.includes(n);
		setTick({ ...t, people: has ? t.people.filter((p) => p !== n) : [...t.people, n], locked: [] });
	}
	function setMode(line: number, amount: number, mode: string) {
		buzz('tap');
		setTick({ ...(convertLine(tickOf(line), amount, mode) as unknown as Tick), line });
	}
	function setValue(line: number, amount: number, n: string, v: number) {
		setTick({ ...(balanceLine(tickOf(line), amount, n, v) as unknown as Tick), line });
	}
	function giveRest(line: number, amount: number, n: string) {
		const t = tickOf(line);
		setValue(line, amount, n, (Number(t.values[n]) || 0) + lineRest(t, amount));
	}
	async function saveGroup() {
		if (!people.length) return;
		const name = people.join(', ');
		const next = [...groups.filter((g) => g.name !== name), { name, members: [...people] }];
		await run('setting.set', { key: 'split.groups', value: next }, 'Group saved');
		groups = next;
	}
	async function deleteGroup(g: Group) {
		if (armed !== g.name) {
			armed = g.name;
			setTimeout(() => (armed = ''), 3000);
			return;
		}
		const next = groups.filter((x) => x.name !== g.name);
		await run('setting.set', { key: 'split.groups', value: next }, 'Group deleted');
		groups = next;
	}
	function doImport() {
		const parsed = parseCashewSplit(importText);
		if (!parsed) {
			error = 'That is not a Cashew Bill Splitter summary.';
			return;
		}
		const me = importMe || (parsed.people as { name: string }[]).find((p) => /^(me|you)$/i.test(p.name))?.name || '';
		const d = cashewSplitToDetail(parsed, lines, me);
		people = d.people;
		ticks = d.items;
		overrides = Object.fromEntries(Object.entries(d.overrides as Record<string, number>).map(([k, v]) => [k, String(v)]));
		importing = false;
		error = d.unmatched.length ? `Not matched to a bill line: ${d.unmatched.join(', ')}` : '';
		buzz('select');
	}
	async function save() {
		const shares = people.map((n) => ({ name: n, amount_minor: Math.round((result.shares[n] ?? 0) * 100) })).filter((s) => s.amount_minor > 0);
		if (!shares.length) {
			error = 'Nobody else has a part yet.';
			return;
		}
		busy = true;
		error = '';
		try {
			await run('split.set', { txn_id: txnId, shares, detail }, 'Split saved');
			buzz('success');
			editing = false;
		} catch (e) {
			buzz('warn');
			error = message(e);
		} finally {
			busy = false;
		}
	}
	async function removeSplit() {
		await run('split.remove', { txn_id: txnId }, 'Split removed');
		editing = false;
	}
	// Paid back: the money that came in for it (best match first: the same amount, then the
	// name in the bank text, then the nearest amount), or cash. Undo puts it back.
	let picking = $state<string | null>(null);
	function creditsFor(s: SplitShare) {
		const first = s.name.split(/\s+/)[0].toLowerCase();
		const score = (c: { amount_minor: number; text: string }) =>
			(Math.abs(c.amount_minor - s.amount_minor) <= 100 ? 0 : 2) + (c.text.toLowerCase().includes(first) ? 0 : 1) + Math.abs(c.amount_minor - s.amount_minor) / 1e9;
		return [...(split?.credits ?? [])].sort((a, b) => score(a) - score(b)).slice(0, 4).map((c) => ({ ...c, best: score(c) < 1 }));
	}
	async function settle(s: SplitShare, credit?: string) {
		buzz(s.settled_at ? 'tap' : 'success');
		picking = null;
		if (s.settled_at) await run('split.unsettle', { id: s.id }, `${s.name}: not paid back`);
		else await run('split.settle', credit ? { id: s.id, txn_id: credit } : { id: s.id }, `${s.name} paid back`);
	}
	const settledWith = (s: SplitShare) => (s.settled_txn_id ? 'with a payment' : 'in cash');
	async function share() {
		const head = `${bill?.merchant ?? 'Bill'} · ${inr(paidMinor)}`;
		const rows = editing
			? people.map((n) => `${n} owes ${inr(Math.round((result.shares[n] ?? 0) * 100))}`)
			: (split?.shares ?? []).map((s) => `${s.name} ${s.settled_at ? 'paid back' : 'owes'} ${inr(s.amount_minor)}`);
		const text = [head, ...rows].join('\n');
		shareText = text;
		// Over plain http (the home network) the browser has no share sheet and no clipboard
		// API: copy through a hidden text box, and show the text so it can be copied by hand.
		try {
			if (navigator.share) {
				await navigator.share({ text });
				return;
			}
			if (navigator.clipboard && window.isSecureContext) {
				await navigator.clipboard.writeText(text);
				toast('Split copied');
				return;
			}
		} catch {
			return; /* the user closed the share sheet */
		}
		const ta = document.createElement('textarea');
		ta.value = text;
		ta.setAttribute('readonly', '');
		ta.style.position = 'fixed';
		ta.style.opacity = '0';
		document.body.appendChild(ta);
		ta.select();
		const ok = document.execCommand('copy');
		ta.remove();
		toast(ok ? 'Split copied' : 'Copy the text below');
	}
	let shareText = $state('');
	const rupees = (n: number) => inr(Math.round(n * 100));
</script>

<article class="slip" aria-label="Bill{bill?.merchant ? ` from ${bill.merchant}` : ''}">
	<header>
		<b class="shop">{bill?.merchant ?? (editing ? 'Split this payment' : 'Payment')}</b>
		{#if bill?.bill_on}<span>{dayLabel(bill.bill_on)}{bill.details?.time ? ` · ${bill.details.time}` : ''}</span>{/if}
	</header>

	{#if editing}
		<div class="rule"></div>
		<div class="people">
			{#each everyone as n (n)}
				<span class="pchip" style:--c={color(n)}>
					<span class="av">{personInitials(n)}</span>{n}
					{#if n !== 'You'}<button type="button" class="x" aria-label="Remove {n}" onclick={() => dropPerson(n)}>×</button>{/if}
				</span>
			{/each}
		</div>
		<form class="addp" onsubmit={(e) => (e.preventDefault(), addPerson(typed))}>
			<input bind:value={typed} placeholder="Find or add a person" maxlength="40" aria-label="Add a person" />
			<button type="submit" disabled={!typed.trim()}>Add</button>
		</form>
		{#if groups.length || known.some((k) => !people.includes(k))}
			<div class="chips">
				{#each groups as g (g.name)}
					<span class="group">
						<button type="button" class="chip" onclick={() => g.members.forEach(addPerson)}>👥 {g.name}</button>
						<button type="button" class="gx" aria-label="Delete group {g.name}" onclick={() => deleteGroup(g)}>{armed === g.name ? 'delete?' : '×'}</button>
					</span>
				{/each}
				{#each known.filter((k) => !people.includes(k) && (!typed.trim() || k.toLowerCase().includes(typed.trim().toLowerCase()))).slice(0, typed.trim() ? 30 : 12) as k (k)}
					<button type="button" class="chip" onclick={() => addPerson(k)}>+ {k}</button>
				{/each}
			</div>
		{/if}
		{#if people.length > 1}<button type="button" class="link small" onclick={saveGroup}>Save these people as a group</button>{/if}
	{/if}

	<div class="rule"></div>
	<ul class="lines">
		{#each lines as l (l.line)}
			{@const t = editing ? tickOf(l.line) : null}
			{@const seen = !editing && saved ? lineShares(saved, l.line, l.amount) : []}
			<li class:open={editing && openLine === l.line}>
				<button type="button" class="row" disabled={!editing || people.length === 0} onclick={() => (openLine = openLine === l.line ? null : l.line)}>
					<span class="d">{l.description}</span>
					<span class="num">{rupees(l.amount)}</span>
				</button>
				{#if editing && t}
					<div class="ticks">
						{#each everyone as n (n)}
							<button
								type="button"
								class="tick"
								style:--c={color(n)}
								aria-pressed={t.people.includes(n)}
								aria-label="{n} shared {l.description}"
								onclick={() => toggle(l.line, n)}>{personInitials(n)}</button
							>
						{/each}
						{#if t.people.length > 1}<button type="button" class="mode" aria-expanded={openLine === l.line} onclick={() => (openLine = openLine === l.line ? null : l.line)}>{MODES.find((m) => m[0] === t.mode)?.[1] ?? 'Even'} ▾</button>{/if}
					</div>
					{#if openLine === l.line && t.people.length > 1}
						<div class="seg" role="radiogroup" aria-label="How to split {l.description}">
							{#each MODES as [m, label] (m)}
								<button type="button" role="radio" aria-checked={t.mode === m} onclick={() => setMode(l.line, l.amount, m)}>{label}</button>
							{/each}
						</div>
						{#if t.mode !== 'even'}
							<div class="steps">
								{#each t.people as n (n)}
									<div class="step">
										<span class="who"><span class="av sm" style:--c={color(n)}>{personInitials(n)}</span>{n}</span>
										<Stepper
											label="{n}, {l.description}"
											value={Number(t.values[n]) || 0}
											step={t.mode === 'percent' ? 5 : t.mode === 'amount' ? 10 : 1}
											unit={t.mode === 'percent' ? '%' : t.mode === 'amount' ? '₹' : '×'}
											onset={(v) => setValue(l.line, l.amount, n, v)}
										/>
									</div>
								{/each}
							</div>
							{@const rest = lineRest(t, l.amount)}
							{#if Math.abs(rest) > 0.005}
								<p class="rest">
									{rest > 0 ? 'Not given yet' : 'Given too much'}: {t.mode === 'percent' ? `${Math.round(rest * 100) / 100}%` : rupees(rest)} → give to
									{#each t.people as n (n)}<button type="button" class="chip sm" onclick={() => giveRest(l.line, l.amount, n)}>{n}</button>{/each}
								</p>
							{/if}
						{/if}
					{/if}
				{:else if seen.length}
					<div class="ticks look">
						{#each seen as s (s.name)}<span class="part" style:--c={color(s.name)}><span class="av sm">{personInitials(s.name)}</span>{s.name === 'You' ? 'You' : s.name.split(' ')[0]} {rupees(s.amount)}</span>{/each}
					</div>
				{/if}
			</li>
		{/each}
	</ul>

	{#if extras.length}
		<div class="rule"></div>
		<ul class="lines soft">
			{#each extras as x (x.label)}<li><span class="row plain"><span class="d">{x.label}</span><span class="num">{rupees(x.amount)}</span></span></li>{/each}
		</ul>
		{#if editing && result.sharing?.length}<p class="muted small">Tax and charges: {rupees(result.extraEach)} each, shared by everyone on the bill.</p>{/if}
	{/if}
	<p class="total"><span>TOTAL</span><span class="num">{inr(bill?.total_minor ?? paidMinor)}</span></p>

	<!-- tear here -->
	{#if editing}
		<div class="tear" aria-hidden="true"></div>
		<ul class="stubs">
			{#each everyone as n (n)}
				<li style:--c={color(n)}>
					<span class="who"><span class="av sm">{personInitials(n)}</span>{n}</span>
					{#if n === 'You'}
						<span class="num">{rupees(result.mine)}</span>
					{:else}
						<input
							class="num"
							inputmode="decimal"
							placeholder={String(Math.round((result.computed?.[n] ?? 0) * 100) / 100)}
							bind:value={overrides[n]}
							aria-label="{n}'s part (type to fix it)"
						/>
					{/if}
				</li>
			{/each}
		</ul>
		{#if Object.values(overrides).some((v) => v.trim())}<button type="button" class="link small" onclick={() => (overrides = {})}>Reset to the worked-out split</button>{/if}
		<p class="check" class:bad={!result.ok}>
			{result.ok ? `Adds up to ${inr(paidMinor)} ✓` : `The parts add up to more than ${inr(paidMinor)}`}
		</p>
		{#if importing}
			<textarea bind:value={importText} rows="6" placeholder="Paste the Summary from Cashew's Bill Splitter"></textarea>
			<input bind:value={importMe} placeholder="Your name in that summary (if not Me)" />
			<button type="button" onclick={doImport} disabled={!importText.trim()}>Use this split</button>
		{/if}
		{#if error}<p class="err" role="alert">{error}</p>{/if}
		<div class="acts">
			<button type="button" class="primary" disabled={busy || !people.length || !result.ok} onclick={save}>Save the split</button>
			<button type="button" onclick={() => (editing = false)}>Cancel</button>
		</div>
		<div class="acts links">
			<button type="button" class="link small" onclick={() => (importing = !importing)}>Import from Cashew</button>
			{#if people.length}<button type="button" class="link small" onclick={share}>Share</button>{/if}
			{#if split}<button type="button" class="link small danger" onclick={removeSplit}>Remove the split</button>{/if}
		</div>
	{:else if split}
		<div class="tear" aria-hidden="true"></div>
		<ul class="stubs">
			<li style:--c={color('You')}><span class="who"><span class="av sm">{personInitials('You')}</span>You</span><span class="num">{inr(split.mine_minor)}</span></li>
			{#each split.shares as s (s.id)}
				<li style:--c={color(s.name)}>
					<span class="who"><span class="av sm">{personInitials(s.name)}</span>{s.name}<em class:paid={!!s.settled_at}>{s.settled_at ? 'paid back' : 'owes'}</em></span>
					<span class="num">{inr(s.amount_minor)}</span>
					{#if s.settled_at}
						<button type="button" class="paidbtn" aria-pressed="true" title="Paid back {settledWith(s)}" onclick={() => settle(s)}>Undo</button>
					{:else}
						<button type="button" class="paidbtn" aria-expanded={picking === s.id} onclick={() => (picking = picking === s.id ? null : s.id)}>Paid?</button>
					{/if}
				</li>
				{#if picking === s.id}
					<li class="pick">
						<span class="muted small">How did {s.name} pay you back?</span>
						{#each creditsFor(s) as c (c.txn_id)}
							<button type="button" class="credit" class:best={c.best} onclick={() => settle(s, c.txn_id)}>
								<span class="ct">{c.text}<small>{dayLabel(c.booked_on)}{c.best ? ' · looks like it' : ''}</small></span>
								<span class="num">+{inr(c.amount_minor)}</span>
							</button>
						{/each}
						<button type="button" class="credit" onclick={() => settle(s)}><span class="ct">In cash</span></button>
					</li>
				{/if}
			{/each}
		</ul>
		<div class="acts links">
			<button type="button" class="link" onclick={start}>Change the split</button>
			<button type="button" class="link" onclick={share}>Share</button>
		</div>
	{:else}
		<button type="button" class="splitbtn" onclick={start}>Split this {bill ? 'bill' : 'payment'} with people</button>
	{/if}

	{#if shareText}
		<pre class="sharetext" aria-label="The split as text">{shareText}</pre>
	{/if}
	{#if bill}
		<button class="photo" type="button" onclick={onphoto}>
			<img src={photoUrl(bill.id)} alt="" loading="lazy" /><span>See the photo</span>
		</button>
	{/if}
</article>

<style>
	.slip {
		background: var(--surface);
		color: var(--fg);
		border-radius: 4px;
		padding: var(--s-4) var(--s-4) var(--s-4);
		margin: var(--s-2) 0 var(--s-3);
		mask:
			conic-gradient(from -45deg at bottom, #0000, #000 1deg 89deg, #0000 90deg) bottom / 14px 51% repeat-x,
			conic-gradient(from 135deg at top, #0000, #000 1deg 89deg, #0000 90deg) top / 14px 51% repeat-x;
		font-size: 0.92rem;
	}
	header {
		display: grid;
		justify-items: center;
		text-align: center;
		gap: 2px;
	}
	.shop {
		font-size: 1.05rem;
		letter-spacing: 0.06em;
		text-transform: uppercase;
	}
	header span,
	.soft {
		color: var(--muted);
	}
	.rule {
		border-top: 2px dashed var(--line);
		margin: var(--s-2) 0;
	}
	.tear {
		border-top: 2px dashed var(--muted);
		margin: var(--s-3) -16px var(--s-2);
		position: relative;
	}
	.tear::before {
		content: '✂';
		position: absolute;
		left: 10px;
		top: -0.8em;
		color: var(--muted);
		background: var(--surface);
		padding: 0 4px;
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.row {
		display: flex;
		justify-content: space-between;
		gap: var(--s-3);
		width: 100%;
		padding: 5px 0;
		background: none;
		color: inherit;
		text-align: left;
		font: inherit;
		min-height: 32px;
	}
	.row:disabled {
		opacity: 1;
	}
	.lines > li.open {
		background: var(--bg);
		border-radius: 10px;
		padding: 4px 8px 8px;
		margin: 4px -8px;
	}
	.num {
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.total {
		display: flex;
		justify-content: space-between;
		margin: var(--s-2) 0 0;
		font-weight: 800;
		font-size: 1.05rem;
	}
	.ticks {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
		align-items: center;
		padding: 2px 0 6px;
	}
	.av,
	.tick {
		display: inline-grid;
		place-items: center;
		border-radius: 50%;
		font-weight: 700;
		color: #111;
		background: var(--c);
		flex: none;
	}
	.av {
		width: 26px;
		height: 26px;
		font-size: 0.7rem;
	}
	.av.sm {
		width: 22px;
		height: 22px;
		font-size: 0.62rem;
	}
	.stubs .av {
		background: var(--c);
	}
	.tick {
		width: 36px;
		height: 36px;
		min-width: 36px;
		min-height: 36px;
		aspect-ratio: 1;
		border-radius: 50%;
		padding: 0;
		font-size: 0.72rem;
	}
	.tick[aria-pressed='false'] {
		background: none;
		color: var(--muted);
		box-shadow: inset 0 0 0 2px var(--c);
		opacity: 0.6;
	}
	.mode {
		margin-left: auto;
		min-height: 34px;
		padding: 0 12px;
		border-radius: 999px;
		background: var(--bg);
		color: var(--accent-ink);
		font-size: 0.8rem;
		font-weight: 650;
	}
	.part {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding: 2px 8px 2px 2px;
		border-radius: 999px;
		background: var(--bg);
		font-size: 0.76rem;
		font-variant-numeric: tabular-nums;
	}
	.part .av {
		background: var(--c);
	}
	.sharetext {
		white-space: pre-wrap;
		user-select: all;
		background: var(--bg);
		border-radius: 10px;
		padding: 10px 12px;
		margin: var(--s-2) 0 0;
		font-size: 0.85rem;
	}
	.seg {
		display: flex;
		border: 1px solid var(--line);
		border-radius: 999px;
		overflow: hidden;
		margin: 4px 0 8px;
	}
	.seg button {
		flex: 1;
		min-height: 36px;
		background: none;
		color: var(--fg);
		padding: 0;
	}
	.seg button[aria-checked='true'] {
		background: var(--accent);
		color: var(--on-accent);
		font-weight: 700;
	}
	.steps {
		display: grid;
		gap: 6px;
	}
	.step {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: var(--s-2);
	}
	.who {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		min-width: 0;
	}
	.rest {
		font-size: 0.8rem;
		color: var(--accent-ink);
		display: flex;
		flex-wrap: wrap;
		gap: 4px;
		align-items: center;
		margin: 6px 0 0;
	}
	.people,
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.pchip {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 3px 4px 3px 3px;
		border-radius: 999px;
		background: var(--bg);
		box-shadow: inset 0 0 0 1px var(--c);
	}
	.pchip .av {
		background: var(--c);
	}
	.x,
	.gx {
		background: none;
		color: var(--muted);
		padding: 0 6px;
		min-height: 28px;
	}
	.addp {
		display: flex;
		gap: 6px;
		margin: 8px 0;
	}
	.addp input {
		flex: 1;
	}
	.chip {
		min-height: 34px;
		padding: 0 12px;
		border-radius: 999px;
		background: var(--bg);
		color: var(--fg);
	}
	.chip.sm {
		min-height: 28px;
		padding: 0 8px;
		font-size: 0.78rem;
	}
	.group {
		display: inline-flex;
		align-items: center;
	}
	.stubs li {
		display: flex;
		align-items: center;
		gap: var(--s-2);
		padding: 6px 0;
		border-bottom: 1px dashed var(--line);
	}
	.stubs .who {
		flex: 1;
	}
	.stubs input {
		width: 7em;
		text-align: right;
		min-height: 36px;
	}
	em {
		font-style: normal;
		font-size: 0.72rem;
		padding: 0 6px;
		border-radius: 4px;
		margin-left: 4px;
		background: color-mix(in srgb, var(--accent) 22%, transparent);
		color: var(--accent-ink);
	}
	em.paid {
		background: color-mix(in srgb, var(--in) 22%, transparent);
		color: var(--in);
	}
	.paidbtn {
		min-height: 34px;
		min-width: 52px;
		padding: 0 10px;
		border-radius: 999px;
		background: var(--bg);
		color: var(--fg);
	}
	.stubs li.pick {
		display: grid;
		gap: 6px;
		border-bottom: 0;
	}
	.credit {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: var(--s-2);
		width: 100%;
		min-height: 48px;
		padding: 6px 12px;
		border-radius: 10px;
		background: var(--bg);
		color: var(--fg);
		text-align: left;
	}
	.credit.best {
		box-shadow: inset 0 0 0 2px var(--in);
	}
	.credit .num {
		color: var(--in);
	}
	.ct {
		display: grid;
		min-width: 0;
		overflow-wrap: anywhere;
	}
	.ct small {
		color: var(--muted);
	}
	.paidbtn[aria-pressed='true'] {
		color: var(--in);
	}
	.check {
		margin: 6px 0;
		color: var(--in);
		font-size: 0.85rem;
	}
	.check.bad,
	.err,
	.danger {
		color: var(--out);
	}
	.acts {
		display: flex;
		gap: var(--s-2);
		margin-top: var(--s-2);
	}
	.acts .primary {
		flex: 1;
	}
	.acts.links {
		flex-wrap: wrap;
		gap: var(--s-4);
	}
	.link {
		background: none;
		padding: 0;
		min-height: 40px;
		color: var(--accent-ink);
	}
	.small {
		font-size: 0.85rem;
	}
	.splitbtn {
		width: 100%;
		margin-top: var(--s-3);
		min-height: 48px;
		border-radius: 999px;
		background: var(--bg);
		color: var(--accent-ink);
		font-weight: 650;
	}
	textarea,
	.slip > input {
		width: 100%;
		margin-top: 6px;
	}
	.photo {
		display: flex;
		align-items: center;
		gap: var(--s-2);
		width: 100%;
		margin-top: var(--s-3);
		padding: 6px;
		background: var(--bg);
		border-radius: 10px;
		color: var(--fg);
		min-height: 48px;
	}
	.photo img {
		width: 36px;
		height: 36px;
		object-fit: cover;
		border-radius: 6px;
	}
</style>
