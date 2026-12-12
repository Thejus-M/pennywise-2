<!-- Split a payment with people (Pennywise 1's bill splitter). In the payment
     sheet for money out: who owes what, paid back or not; "Split with people"
     opens the splitter. With a read bill, each line can go to some people;
     tax and charges are shared by everyone on the bill. -->
<script lang="ts" module>
	export type SplitShare = {
		id: string;
		person_id: string;
		name: string;
		amount_minor: number;
		settled_at: string | null;
		settled_txn_id: string | null;
	};
	export type Credit = { txn_id: string; booked_on: string; text: string; amount_minor: number };
	export type Split = { id: string; mine_minor: number; shares: SplitShare[]; detail: any; credits?: Credit[] };
</script>

<script lang="ts">
	import { api } from './api.ts';
	import type { Bill } from './bills.ts';
	import { buzz } from './haptics.ts';
	import { run } from './ledger.svelte.ts';
	import { inr } from './money.ts';
	import Sheet from './Sheet.svelte';
	import { personInitials, splitColor, splitShares } from './split/maths.ts';

	let { split, bills, txnId, paidMinor }: { split: Split | null; bills: Bill[]; txnId: string; paidMinor: number } = $props();

	type Tick = { line: number; people: string[]; mode: string; values: Record<string, number> };
	let open = $state(false);
	let people = $state<string[]>([]);
	let ticks = $state<Tick[]>([]);
	let overrides = $state<Record<string, string>>({});
	let known = $state<string[]>([]);
	let typed = $state('');
	let busy = $state(false);
	let error = $state('');

	const paid = $derived(paidMinor / 100);
	const bill = $derived(bills.find((b) => b.link_state === 'linked' && b.details?.items?.length) ?? null);
	const items = $derived(
		bill
			? (bill.details!.items ?? [])
					.map((it, i) => ({ line: i + 1, amount: Number(it.amount) || 0, description: it.description ?? `Line ${i + 1}` }))
					.filter((x) => x.amount > 0)
			: [{ line: 0, amount: paid, description: 'The whole payment' }]
	);
	const detail = $derived({
		people,
		// Every line has its people: a line nobody changed is shared by everyone.
		items: items.map((it) => tickOf(it.line)),
		overrides: Object.fromEntries(Object.entries(overrides).filter(([, v]) => v.trim() !== '').map(([k, v]) => [k, Number(v)]))
	});
	type Result = { shares: Record<string, number>; mine: number; ok: boolean };
	const result = $derived(splitShares(items, detail, paid) as Result);
	const everyone = $derived(['You', ...people]);

	async function start() {
		buzz('tap');
		error = '';
		const d = split?.detail;
		people = d?.people ?? split?.shares.map((s) => s.name) ?? [];
		ticks = d?.items ?? [];
		overrides = Object.fromEntries(Object.entries(d?.overrides ?? {}).map(([k, v]) => [k, String(v)]));
		if (split && !d) overrides = Object.fromEntries(split.shares.map((s) => [s.name, String(s.amount_minor / 100)]));
		open = true;
		try {
			const r = await api<{ people: { name: string }[] }>('/views/people', { quiet: true });
			known = r.people.map((p) => p.name);
		} catch {
			known = [];
		}
	}
	function tickOf(line: number): Tick {
		// (Reads `people` and `ticks`, so `detail` follows both.)
		return ticks.find((t) => t.line === line) ?? { line, people: ['You', ...people], mode: 'even', values: {} };
	}
	function setTick(t: Tick) {
		ticks = [...ticks.filter((x) => x.line !== t.line), t];
	}
	function addPerson(name: string) {
		const n = name.trim().replace(/\s+/g, ' ');
		typed = '';
		if (!n || /^(you|me)$/i.test(n) || people.some((p) => p.toLowerCase() === n.toLowerCase())) return;
		buzz('tap');
		people = [...people, n];
		// Ticked lines get the new person too (an even split by default).
		ticks = ticks.map((t) => (t.people.length ? { ...t, people: [...t.people, n] } : t));
	}
	function dropPerson(n: string) {
		buzz('tap');
		people = people.filter((p) => p !== n);
		ticks = ticks.map((t) => ({ ...t, people: t.people.filter((p) => p !== n) }));
		const { [n]: _, ...rest } = overrides;
		overrides = rest;
	}
	function toggle(line: number, n: string) {
		buzz('tap');
		const t = tickOf(line);
		const has = t.people.includes(n);
		setTick({ ...t, people: has ? t.people.filter((p) => p !== n) : [...t.people, n] });
	}
	async function save() {
		const shares = people
			.map((n) => ({ name: n, amount_minor: Math.round((result.shares[n] ?? 0) * 100) }))
			.filter((s) => s.amount_minor > 0);
		if (!shares.length) {
			error = 'Nobody else has a part yet.';
			return;
		}
		busy = true;
		error = '';
		try {
			await run('split.set', { txn_id: txnId, shares, detail }, 'Split saved');
			buzz('select');
			open = false;
		} catch (e) {
			buzz('warn');
			error = e instanceof Error ? e.message : String(e);
		} finally {
			busy = false;
		}
	}
	async function remove() {
		await run('split.remove', { txn_id: txnId }, 'Split removed');
		open = false;
	}
	async function settle(s: SplitShare) {
		await run(s.settled_at ? 'split.unsettle' : 'split.settle', { id: s.id }, s.settled_at ? `${s.name}: not paid back` : `${s.name} paid back`);
	}
</script>

<section class="block">
	{#if split}
		<div class="head">
			<h3>Split</h3>
			<span class="muted small">Your part {inr(split.mine_minor)}</span>
		</div>
		<ul class="shares">
			{#each split.shares as s (s.id)}
				<li>
					<span class="av" style:background={splitColor(s.name, ['You', ...(split.detail?.people ?? split.shares.map((x) => x.name))])}>{personInitials(s.name)}</span>
					<span class="who">{s.name}<span class="muted small">{s.settled_at ? 'Paid back' : 'Owes you'}</span></span>
					<span class="num">{inr(s.amount_minor)}</span>
					<button class="small-btn" aria-pressed={!!s.settled_at} onclick={() => settle(s)}>{s.settled_at ? '✓ Paid' : 'Paid?'}</button>
				</li>
			{/each}
		</ul>
		<button class="link" onclick={start}>Change the split</button>
	{:else}
		<button class="wide" onclick={start}>
			<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="8" cy="9" r="3" /><circle cx="16" cy="9" r="3" /><path d="M3 19c.6-3 2.6-4.5 5-4.5s4.4 1.5 5 4.5M13 15c.8-.4 1.8-.5 3-.5 2.4 0 4.4 1.5 5 4.5" /></svg>
			Split with people
		</button>
	{/if}
</section>

{#if open}
	<Sheet title="Split {inr(-paidMinor)}" onclose={() => (open = false)}>
		<div class="stack">
			<div class="people">
				{#each everyone as n (n)}
					<span class="person" style:--c={splitColor(n, everyone)}>
						<span class="av" style:background={splitColor(n, everyone)}>{personInitials(n)}</span>{n}
						{#if n !== 'You'}<button class="x" aria-label="Remove {n}" onclick={() => dropPerson(n)}>×</button>{/if}
					</span>
				{/each}
			</div>
			<form class="add" onsubmit={(e) => (e.preventDefault(), addPerson(typed))}>
				<input placeholder="Add a person" bind:value={typed} list="split-known" autocomplete="off" />
				<button type="submit" disabled={!typed.trim()}>Add</button>
				<datalist id="split-known">{#each known.filter((k) => !people.includes(k)) as k (k)}<option value={k}></option>{/each}</datalist>
			</form>
			{#if known.filter((k) => !people.includes(k)).length}
				<div class="chips">
					{#each known.filter((k) => !people.includes(k)).slice(0, 8) as k (k)}
						<button class="chip" onclick={() => addPerson(k)}>+ {k}</button>
					{/each}
				</div>
			{/if}

			{#if people.length && bill}
				<h3>Who had what</h3>
				<p class="muted small">Tap people on each line. Tax and charges are shared by everyone on the bill.</p>
				<ul class="lines">
					{#each items as it (it.line)}
						{@const t = tickOf(it.line)}
						<li>
							<div class="lh"><span>{it.description}</span><span class="num">{inr(Math.round(it.amount * 100))}</span></div>
							<div class="ticks">
								{#each everyone as n (n)}
									<button class="tick" aria-pressed={t.people.includes(n)} style:--c={splitColor(n, everyone)} onclick={() => toggle(it.line, n)}>{n}</button>
								{/each}
							</div>
						</li>
					{/each}
				</ul>
			{/if}

			{#if people.length}
				<h3>Each one's part</h3>
				<ul class="result">
					<li><span>You</span><span class="num">{inr(Math.round(result.mine * 100))}</span></li>
					{#each people as n (n)}
						<li>
							<span>{n}</span>
							<input
								class="num"
								inputmode="decimal"
								aria-label="{n}'s part in rupees"
								placeholder={String(result.shares[n] ?? 0)}
								bind:value={overrides[n]}
							/>
						</li>
					{/each}
				</ul>
				<p class="muted small">Type an amount to fix someone's part; the rest is shared by the others.</p>
				{#if !result.ok}<p class="err">The parts add up to more than {inr(paidMinor < 0 ? -paidMinor : paidMinor)}.</p>{/if}
			{/if}
			{#if error}<p class="err">{error}</p>{/if}
			<button class="primary" disabled={busy || !people.length || !result.ok} onclick={save}>Save the split</button>
			{#if split}<button class="link danger" onclick={remove}>Remove the split</button>{/if}
		</div>
	</Sheet>
{/if}

<style>
	.block {
		display: grid;
		gap: var(--s-2);
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: baseline;
	}
	h3 {
		margin: 0;
		font-size: var(--t-base);
	}
	.shares,
	.lines,
	.result {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: var(--s-2);
	}
	.shares li {
		display: flex;
		align-items: center;
		gap: var(--s-2);
	}
	.who {
		flex: 1;
		display: grid;
	}
	.av {
		flex: none;
		display: inline-grid;
		place-items: center;
		width: 28px;
		height: 28px;
		border-radius: 50%;
		font-size: 12px;
		font-weight: 700;
		color: #1a1210;
	}
	.small-btn {
		min-height: 36px;
		padding: 0 var(--s-3);
		font-size: var(--t-sm);
	}
	.small-btn[aria-pressed='true'] {
		color: var(--in, var(--accent-ink));
	}
	.wide {
		display: flex;
		align-items: center;
		justify-content: center;
		gap: var(--s-2);
		width: 100%;
	}
	.link {
		background: none;
		color: var(--accent-ink);
		justify-self: start;
		padding: 0;
		min-height: 40px;
	}
	.danger {
		color: var(--out, #e66);
	}
	.people {
		display: flex;
		flex-wrap: wrap;
		gap: var(--s-2);
	}
	.person {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		padding: 4px 4px 4px 4px;
		border-radius: 999px;
		background: var(--surface);
		font-weight: 600;
	}
	.person .x {
		background: none;
		min-height: 32px;
		padding: 0 8px;
		color: var(--muted);
	}
	.person:not(:has(.x)) {
		padding-right: 12px;
	}
	.add {
		display: flex;
		gap: var(--s-2);
	}
	.add input {
		flex: 1;
	}
	.chips {
		display: flex;
		flex-wrap: wrap;
		gap: var(--s-2);
	}
	.lines li {
		display: grid;
		gap: 6px;
		padding: var(--s-2) 0;
		border-bottom: 1px solid var(--surface);
	}
	.lh {
		display: flex;
		justify-content: space-between;
		gap: var(--s-2);
	}
	.ticks {
		display: flex;
		flex-wrap: wrap;
		gap: 6px;
	}
	.tick {
		min-height: 36px;
		padding: 0 var(--s-3);
		border-radius: 999px;
		font-size: var(--t-sm);
		background: var(--surface);
		border: 2px solid transparent;
	}
	.tick[aria-pressed='true'] {
		border-color: var(--c);
		font-weight: 700;
	}
	.result li {
		display: flex;
		justify-content: space-between;
		align-items: center;
		gap: var(--s-2);
	}
	.result input {
		width: 9em;
		text-align: right;
	}
	.err {
		color: var(--out, #e66);
		margin: 0;
	}
</style>
