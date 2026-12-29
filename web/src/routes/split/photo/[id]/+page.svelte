<script lang="ts">
	// Who had what on a bill that this device read, with no server: at the table, right after the photo.
	// Tap the people once, then tap who had each item. The split stays on this device, and goes over to the
	// bill when the server's full reading has the same items; else the user looks at it here once.
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import InlineEdit from '#lib/ui/InlineEdit.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import PeoplePicker from '#lib/people/PeoplePicker.svelte';
	import ShareSheet from '#lib/split/ShareSheet.svelte';
	import { shareModel } from '#lib/split/share.ts';
	import * as S from '#lib/split/state.ts';
	import { personInitials, splitColor } from '#lib/split/maths.ts';
	import { isoDay, money as r } from '#lib/format.ts';
	import { leaveGuard } from '#lib/leave.ts';
	import { fits } from '#lib/read/items.ts';
	import { looks } from '#lib/read/looks.svelte.ts';
	import { splits } from '#lib/read/splits.svelte.ts';
	import { carry, picksOf, type Held } from '#lib/read/carry.ts';
	import { store, M } from '#lib/store.svelte.ts';

	const asked = $derived(page.params.id ?? '');
	const id = $derived(splits.moved[asked] ?? asked);
	const look = $derived(looks.at[id]);
	/** The server's full reading, when it is there. */
	const bill = $derived.by(() => {
		const b = store.receipts.find((x: any) => x.id === id); // eslint-disable-line @typescript-eslint/no-explicit-any
		return b && !b.scanning && b.items?.length ? b : null;
	});

	const EMPTY: Held = { shop: '', date: '', total: 0, lines: [], draft: { people: [], items: [], overrides: {}, extras: { mode: 'percent', pct: {} } } };
	let h = $state<Held>(structuredClone(EMPTY));
	let from = $state(''); // what the page shows: '' nothing, 'here' this device's reading, 'bill' the full one
	let odd = $state<number[]>([]);
	let base = $state('');
	const same = () => JSON.stringify($state.snapshot(h));
	const dirty = $derived(!!from && !!base && same() !== base);
	leaveGuard(() => dirty, 'This split is not saved. Go again to leave without it.', 'split');

	const tick = (l: S.Line): S.Tick => ({ line: l.line, people: ['You', ...h.draft.people], mode: 'even', values: {} });
	$effect(() => {
		const kept = splits.at[id];
		const [b, l] = [bill, look];
		untrack(() => {
			if (from && dirty) return; // never over what is being typed
			if (b) {
				if (from === 'bill') return;
				const lines = S.billLines(b, b.total);
				const total = Number(b.total) || lines.reduce((a, x) => a + x.amount, 0);
				const c = kept ? carry(kept, lines, total) : null;
				h = { shop: b.merchant ?? '', date: b.date ?? '', total, lines, draft: c?.draft ?? { ...structuredClone(EMPTY).draft, items: lines.map(tick) } };
				odd = c && !c.sure ? c.odd : [];
				from = 'bill';
			} else if (!from && (kept || l?.paper?.items.length)) {
				if (kept) h = structuredClone($state.snapshot(kept));
				else {
					const p = l!.paper!;
					const lines = p.items.map((x, i) => ({ line: i + 1, ...x }));
					const sum = fits(p).sum;
					h = { shop: l!.first?.shop ?? '', date: l!.first?.date ?? isoDay(new Date()), total: p.total ?? sum, lines, draft: { ...structuredClone(EMPTY).draft, items: [] } };
					h.draft.items = lines.map(tick);
				}
				from = 'here';
			} else return;
			base = same();
		});
	});

	const st = $derived(h.lines.length ? S.splitState(h.draft, h.lines, h.total) : null);
	const res = $derived(st?.res);
	const order = $derived(['You', ...h.draft.people]);
	const color = (n: string) => splitColor(n, order);
	const ini = (n: string) => (n === 'You' ? 'You' : personInitials(n));
	const first = (n: string) => n.split(' ')[0];
	const totalOf = (n: string): number => (n === 'You' ? (res?.mine ?? 0) : (res?.shares?.[n] ?? 0));
	const sum = $derived(Math.round(h.lines.reduce((a, l) => a + l.amount, 0) * 100) / 100);
	const rest = $derived(Math.round((h.total - sum) * 100) / 100);
	/** The bill prints a sum of its items, and what was found is not it. */
	const missing = $derived.by(() => {
		const p = look?.paper;
		if (from !== 'here' || !p) return 0;
		return fits({ ...p, items: h.lines as never, total: h.total }).left;
	});

	// ---- the items: a letter can be read wrong, so all of it can be changed here
	const set = (line: number, x: Partial<S.Line>) => (h.lines = h.lines.map((l) => (l.line === line ? { ...l, ...x } : l)));
	function add() {
		const line = Math.max(0, ...h.lines.map((l) => l.line)) + 1;
		const l = { line, description: 'New item', amount: missing > 0 ? missing : 0, qty: null, rate: null };
		h.lines = [...h.lines, l];
		h.draft.items = [...h.draft.items, tick(l)];
	}
	function drop(line: number) {
		const before = $state.snapshot(h) as Held;
		h.lines = h.lines.filter((l) => l.line !== line);
		h.draft.items = h.draft.items.filter((t) => t.line !== line);
		store.toast('The item is removed.', '', undefined, 'split', () => (h = before));
	}

	// ---- who had it
	let sheet = $state<'' | 'people' | 'share'>('');
	let picker = $state<PeoplePicker>();
	const person = (n: string) => (h.draft = h.draft.people.includes(n) ? S.removePerson(h.draft, n) : S.addPerson(h.draft, n));
	const toggle = (line: number, n: string) => (h.draft = S.toggle(h.draft, line, n));
	const byPiece = (l: S.Line, t: S.Tick) => (h.draft = S.setMode(h.draft, l.line, l.amount, t.mode === 'shares' ? 'even' : 'shares'));
	/** Pieces of one person: from none they are off the item. */
	function pieces(l: S.Line, t: S.Tick, n: string, by: number) {
		const now = t.people.includes(n) ? Number(t.values[n]) || 0 : 0;
		const next = Math.max(0, now + by);
		if (!next) return void (now && toggle(l.line, n));
		if (!now) toggle(l.line, n);
		h.draft = S.setValue(h.draft, l.line, n, next);
	}
	const given = (t: S.Tick) => t.people.reduce((a, n) => a + (Number(t.values[n]) || 0), 0);

	// ---- save
	let busy = $state(false);
	const why = $derived(
		!h.draft.people.length ? 'Add the people first.'
		: !(h.total > 0) ? 'Type the total of the bill.'
		: st?.problem ? st.problem.text
		: ''
	);
	async function save() {
		if (why || busy) return;
		busy = true;
		const now = same();
		let ok: boolean;
		if (from === 'bill' && !store.offline) {
			ok = !!(await store.assignReceipt(id, picksOf(h.draft)));
			if (ok) await splits.drop(id);
			if (ok) store.toast(bill?.transactionId ? 'Split saved.' : 'Split saved. It counts when the payment of this bill comes.', 'credit');
		} else {
			ok = await splits.save(id, $state.snapshot(h) as Held);
			store.toast(ok ? 'Split saved on this device. It goes to the bill after the full reading.' : 'This device has no room to save that.', ok ? 'credit' : 'debit');
		}
		if (ok) base = now;
		busy = false;
	}
	const sm = $derived(
		st?.ok && h.draft.people.length
			? shareModel(h.shop || 'Bill', M.formatDate(h.date), { paid: h.total, detail: h.draft, myShare: res!.mine, people: h.draft.people.map((n) => ({ person: n, share: totalOf(n) })) }, { items: h.lines })
			: null
	);
</script>

<main class="pw-page page">
	<PageHeader way={false} title={h.shop || 'Split the bill'} back="/receipts" backLabel="Back to the receipts" sub={from ? [h.date && M.formatDate(h.date), dirty ? 'not saved' : splits.at[id] ? 'saved on this device' : ''].filter(Boolean).join(' · ') : 'Split'}>
		{#snippet actions()}{#if sm}<Button onclick={() => (sheet = 'share')}><Icon name="up" size={16} /> Share</Button>{/if}{/snippet}
	</PageHeader>

	{#if !from}
		{#if look?.state === 'wait' || look?.state === 'read'}<EmptyState title="Reading the bill" text="The items show here in a few seconds." />
		{:else}<EmptyState title="No items to split yet" text={look?.why || 'The items show here after the photo is read.'}><Button href="/receipts">Back to Receipts</Button></EmptyState>{/if}
	{:else}
		{#if from === 'bill' && splits.at[id]}
			<p class="note" role="status">The full reading is here{odd.length ? `, and ${odd.length} of its items ${odd.length === 1 ? 'is' : 'are'} new or different` : ' with another total'}. Look at the split once, then save it.</p>
		{/if}

		<div class="people" role="group" aria-label="People in the split">
			{#each order as n (n)}
				<div class="person" style="--c:{color(n)}"><span class="av lg">{ini(n)}</span><span class="pn">{first(n)}</span><span class="pt">{r(totalOf(n))}</span></div>
			{/each}
			<button class="person add" onclick={() => (sheet = 'people')} aria-label="Add or remove people"><span class="av lg plus"><Icon name="plus" size={18} /></span><span class="pn">People</span></button>
		</div>

		<section aria-label="Items">
			<div class="bar">
				<h2>Who had what?</h2>
				{#if h.draft.people.length}<Button small kind="quiet" onclick={() => (h.draft = S.setAll(h.draft, 'everyone'))}>All shared</Button>
					<Button small kind="quiet" onclick={() => (h.draft = { ...h.draft, items: h.draft.items.map((t) => ({ ...t, people: [], mode: 'even', values: {} })) })}>Clear</Button>{/if}
			</div>
			<ul class="items">
				{#each h.lines as l (l.line)}
					{@const t = h.draft.items.find((x) => x.line === l.line)}
					{#if t}
						<li class:odd={odd.includes(l.line)}>
							<div class="top">
								<span class="name"><InlineEdit value={l.description} label="Name of the item" editable={from === 'here'} onsave={(v) => { if (v) set(l.line, { description: String(v) }); }} />{#if S.qtyText(l)}<small>{S.qtyText(l)}</small>{/if}</span>
								<span class="amt num"><InlineEdit kind="number" align="right" value={l.amount} text={r(l.amount)} label="Amount of {l.description}" editable={from === 'here'} onsave={(v) => { if (v != null) set(l.line, { amount: Number(v), rate: null }); }} /></span>
								{#if from === 'here'}<button class="x" aria-label="Remove {l.description}" onclick={() => drop(l.line)}><Icon name="close" size={16} /></button>{/if}
							</div>
							{#if h.draft.people.length}
								<div class="who">
									{#each order as n (n)}
										{@const on = t.people.includes(n)}
										{#if t.mode === 'shares'}
											<span class="step" class:on style="--c:{color(n)}"><button aria-label="{n}: one less" disabled={!on} onclick={() => pieces(l, t, n, -1)}>−</button><span><b class="num">{on ? (t.values[n] ?? 0) : 0}</b> {first(n)}</span><button aria-label="{n}: one more" onclick={() => pieces(l, t, n, 1)}>+</button></span>
										{:else}
											<button class="chip" class:on style="--c:{color(n)}" aria-pressed={on} onclick={() => toggle(l.line, n)}>{#if on}<Icon name="check" size={14} />{/if}{first(n)}</button>
										{/if}
									{/each}
									{#if Number(l.qty) > 1}<button class="mode" onclick={() => byPiece(l, t)}>{t.mode === 'shares' ? 'Evenly' : `Count ${l.qty}`}</button>{/if}
								</div>
								{#if t.mode === 'shares' && given(t) !== Number(l.qty)}<p class="hint">{given(t)} of {l.qty} pieces given. Each pays by the pieces they had.</p>
								{:else if !t.people.length}<p class="hint">Nobody picked: it is yours.</p>{/if}
							{/if}
						</li>
					{/if}
				{/each}
			</ul>
			{#if from === 'here'}<div class="more"><Button small kind="quiet" onclick={add}><Icon name="plus" size={16} /> Add an item</Button></div>{/if}
		</section>

		<dl class="sums">
			{#if missing > 0}<div class="warn"><dt>Not found on the photo</dt><dd class="num">{r(missing)}</dd></div>{/if}
			{#if Math.abs(rest) >= 0.01}<div><dt>Items</dt><dd class="num">{r(sum)}</dd></div>
				<div><dt>{rest > 0 ? 'Tax and charges' : 'Discount'} <small>by what each had</small></dt><dd class="num">{r(rest)}</dd></div>{/if}
			<div class="total"><dt>Total paid</dt><dd class="num"><InlineEdit kind="number" align="right" value={h.total} text={r(h.total)} label="Total paid" editable={from === 'here'} onsave={(v) => { if (v != null) h.total = Number(v); }} /></dd></div>
		</dl>
	{/if}
</main>

{#if from}
	<div class="dock">
		{#if why}<span class="hint">{why}</span>{:else}<span class="fig"><small>Your part</small><b class="num">{r(totalOf('You'))}</b></span>{/if}
		{#if !h.draft.people.length}<Button kind="main" onclick={() => (sheet = 'people')}>Add people</Button>
		{:else}<Button kind="main" {busy} disabled={!!why || (!dirty && !!splits.at[id] && from === 'here')} onclick={save}>Save split</Button>{/if}
	</div>
{/if}
{#if sheet === 'people'}
	<Sheet title="Who ate with you?" sub="{order.length} in this split" onclose={() => (sheet = '')}>
		<PeoplePicker bind:this={picker} on={h.draft.people} ontoggle={person} {color} />
		{#snippet foot()}<span class="grow"></span><Button kind="main" onclick={() => { picker?.finish(); sheet = ''; }}>Done</Button>{/snippet}
	</Sheet>
{/if}
{#if sheet === 'share' && sm}<ShareSheet m={sm} onclose={() => (sheet = '')} />{/if}

<style>
	.page { max-width: 640px; padding-bottom: 130px; }
	.note { margin: 12px 0 0; padding: 12px 14px; border-radius: var(--r-lg); background: var(--surface); color: var(--dim-1); font-size: 14px; line-height: 1.45; }
	.people { display: flex; gap: 4px; overflow-x: auto; margin: 16px -4px 0; padding: 2px 4px 6px; scrollbar-width: none; }
	.people::-webkit-scrollbar { display: none; }
	.person { flex: none; display: grid; justify-items: center; gap: 3px; width: 72px; padding: 6px 2px; border: 0; border-radius: var(--r-lg); background: none; color: var(--fg); font: inherit; }
	button.person { cursor: pointer; }
	.av { display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; background: var(--c); color: #111; font-size: 14px; font-weight: 800; letter-spacing: -.02em; }
	.av.plus { background: var(--chip); color: var(--dim-1); }
	.pn { max-width: 68px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 13px; font-weight: 600; }
	.pt { font-family: var(--mono); font-size: 12px; font-weight: 700; color: var(--dim-2); }
	.bar { display: flex; align-items: center; gap: 4px; margin: 14px 4px 6px; }
	h2 { flex: 1; margin: 0; font-size: 16px; }
	.items { list-style: none; margin: 0; padding: 0; border-radius: var(--radius-card); background: var(--surface); }
	li { display: grid; gap: 8px; padding: 12px 14px; }
	li + li { border-top: 1px solid var(--hairline); }
	li.odd { box-shadow: inset 3px 0 0 var(--accent); }
	.top { display: flex; align-items: center; gap: 10px; }
	.name { flex: 1; min-width: 0; font-size: 15px; font-weight: 600; overflow-wrap: anywhere; }
	.name small, .sums small { color: var(--dim-2); font-size: 13px; font-weight: 400; }
	.amt { flex: none; font-size: 15px; font-weight: 700; }
	.x { flex: none; display: grid; place-items: center; width: 44px; height: 44px; margin: -8px -12px -8px -8px; border: 0; background: none; color: var(--dim-3, var(--dim-2)); cursor: pointer; }
	.who { display: flex; flex-wrap: wrap; gap: 8px; }
	.chip, .step, .mode { min-height: 44px; border: 0; border-radius: var(--r-pill, 999px); font: inherit; font-size: 14px; }
	.chip { display: inline-flex; align-items: center; gap: 6px; padding: 0 14px; background: var(--chip); color: var(--dim-1); cursor: pointer; }
	.chip.on { background: var(--c); color: #111; font-weight: 700; }
	.step { display: inline-flex; align-items: center; background: var(--chip); color: var(--dim-1); }
	.step.on { box-shadow: inset 0 0 0 2px var(--c); color: var(--fg); }
	.step button { width: 44px; height: 44px; border: 0; background: none; color: inherit; font: inherit; font-size: 20px; cursor: pointer; }
	.step button:disabled { opacity: .35; }
	.mode { padding: 0 10px; background: none; color: var(--accent); cursor: pointer; }
	.hint { margin: 0; color: var(--dim-2); font-size: 13px; }
	.more { margin-top: 4px; }
	.sums { display: grid; gap: 8px; margin: 14px 14px 0; font-size: 14px; }
	.sums div { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; color: var(--dim-1); }
	.sums dd { margin: 0; }
	.sums .total { color: var(--fg); font-size: 17px; font-weight: 700; }
	.sums .warn { color: var(--debit); }
	.dock { position: fixed; z-index: 20; left: 12px; right: 12px; bottom: calc(var(--tabbar-h, 65px) + 3px + var(--dock-h, 0px)); max-width: 616px; margin: 0 auto; display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 8px 8px 16px; border-radius: var(--r-lg); background: var(--raised); box-shadow: 0 12px 40px rgb(0 0 0 / .45), 0 2px 8px rgb(0 0 0 / .3); }
	.fig { display: grid; font-size: 18px; }
	.fig small { color: var(--dim-2); font-size: 12px; }
	.grow { flex: 1; }
	@media (min-width: 900px) { .dock { bottom: 20px; } }
</style>
