<script lang="ts">
	import { goto } from '$app/navigation';
	// Who had what on a bill that this device read, with no server: at the table, right after the photo.
	// Tap an item, then the people who had it. Nobody is picked by itself. The split stays on this device, and goes over to the
	// bill when the server's full reading has the same items; else the user looks at it here once.
	import { page } from '$app/state';
	import { untrack } from 'svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import InlineEdit from '#lib/ui/InlineEdit.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import Ask from '#lib/ui/Ask.svelte';
	import ItemPeople from '#lib/split/ItemPeople.svelte';
	import SplitHow from '#lib/split/SplitHow.svelte';
	import ExtrasHow from '#lib/split/ExtrasHow.svelte';
	import PeoplePicker from '#lib/people/PeoplePicker.svelte';
	import ShareSheet from '#lib/split/ShareSheet.svelte';
	import { billExtras, shareModel } from '#lib/split/share.ts';
	import * as S from '#lib/split/state.ts';
	import { personInitials, splitColor } from '#lib/split/maths.ts';
	import { isoDay, money as r } from '#lib/format.ts';
	import { leaveGuard } from '#lib/leave.ts';
	import { fits, sumCheck } from '#lib/read/items.ts';
	import { looks } from '#lib/read/looks.svelte.ts';
	import { splits } from '#lib/read/splits.svelte.ts';
	import { carry, extrasOf, picksOf, type Held } from '#lib/read/carry.ts';
	import { store, M } from '#lib/store.svelte.ts';

	const asked = $derived(page.params.id ?? '');
	const id = $derived(splits.moved[asked] ?? asked);
	const look = $derived(looks.at[id]);
	/** The server's full reading, when it is there. */
	const bill = $derived.by(() => {
		const b = store.receipts.find((x: any) => x.id === id); // eslint-disable-line @typescript-eslint/no-explicit-any
		return b && !b.scanning && (b.items?.length || (b.kind === 'upi' && Number(b.total) > 0)) ? b : null;
	});

	// The photo beside the items, to check them: the one on this device first, else the server's copy.
	let pic = $state(''), showPic = $state(false);
	// The user has the paper bill in hand: the photo can go away, and stays away on this device.
	let noPic = $state(typeof localStorage !== 'undefined' && localStorage.getItem('pw-split-no-photo') === '1');
	const setNoPic = (v: boolean) => { noPic = v; try { localStorage.setItem('pw-split-no-photo', v ? '1' : '0'); } catch { /* private mode */ } };
	$effect(() => {
		const key = id, online = !store.offline && !!store.receipts.find((x: any) => x.id === key); // eslint-disable-line @typescript-eslint/no-explicit-any
		let url = '', gone = false;
		void looks.photo(key).then((f) => {
			if (gone) return;
			if (f && !/pdf/i.test(f.type)) pic = url = URL.createObjectURL(f);
			else pic = online ? store.photoUrl(key) : '';
		});
		return () => { gone = true; if (url) URL.revokeObjectURL(url); };
	});

	const EMPTY: Held = { shop: '', date: '', total: 0, lines: [], draft: { people: [], items: [], overrides: {}, extras: { mode: 'equal', pct: {} } } };
	let h = $state<Held>(structuredClone(EMPTY));
	let from = $state(''); // what the page shows: '' nothing, 'here' this device's reading, 'bill' the full one
	let odd = $state<number[]>([]);
	let base = $state('');
	let had = false; // the split of this device is in what the page shows
	const same = () => JSON.stringify($state.snapshot(h));
	const dirty = $derived(!!from && !!base && same() !== base);
	leaveGuard(() => dirty, 'This split is not saved. Go again to leave without it.', 'split');

	// A UPI screen that has its payment: the payment's own split page.
	$effect(() => {
		if (bill && !bill.items?.length && bill.transactionId) void goto(`/split/${bill.transactionId}`, { replaceState: true });
	});
	const tick = (l: S.Line): S.Tick => ({ line: l.line, people: [], mode: 'even', values: {} });
	$effect(() => {
		const kept = splits.at[id];
		const [b, l] = [bill, look];
		untrack(() => {
			if (from && dirty) return; // never over what is being typed
			if (b) {
				if (from === 'bill' && (had || !kept)) return;
				const lines = S.billLines(b, b.total);
				const total = Number(b.total) || lines.reduce((a, x) => a + x.amount, 0);
				const c = kept ? carry(kept, lines, total) : null;
				h = { shop: b.merchant ?? '', date: b.date ?? '', total, lines, draft: c?.draft ?? { ...structuredClone(EMPTY).draft, items: lines.map(tick) } };
				odd = c && !c.sure ? c.odd : [];
				// One amount with no items (a UPI screen): it is split as a whole.
				if (!b.items?.length) {
					// The split held on this device first, else the one on the bill.
					const w = kept?.draft.whole ? { ...kept.draft.whole, people: kept.draft.people } : b.assignWhole;
					h.lines = lines.map((x) => ({ ...x, description: 'Whole payment' }));
					h.draft = { ...h.draft, people: [...(w?.people ?? [])], whole: { mode: w?.mode ?? 'equal', values: { ...w?.values } } };
				}
				from = 'bill';
				had = !!kept;
			} else if ((!from || (kept && !had)) && (kept || l?.paper?.items.length)) {
				if (kept) h = structuredClone($state.snapshot(kept));
				else {
					const p = l!.paper!;
					const lines = p.items.map((x, i) => ({ line: i + 1, ...x }));
					const sum = fits(p).sum;
					h = { shop: l!.first?.shop ?? '', date: l!.first?.date ?? isoDay(new Date()), total: p.total ?? sum, lines, draft: { ...structuredClone(EMPTY).draft, items: [] } };
					h.draft.items = lines.map(tick);
				}
				from = 'here';
				had = !!kept;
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
	const totalOf = (n: string): number => (n === 'You' ? S.minePart(h.draft, h.lines, res) : (res?.shares?.[n] ?? 0));
	const sum = $derived(Math.round(h.lines.reduce((a, l) => a + l.amount, 0) * 100) / 100);
	const rest = $derived(Math.round((h.total - sum) * 100) / 100);
	/** The bill prints a sum of its items, and what was found is not it. */
	const billTax = $derived(billExtras({ taxes: bill?.taxes }).reduce((a, x) => a + x.amount, 0));
	/** The arithmetic of the bill: each line, the items, tax and the total. */
	const check = $derived(from === 'bill' && !bill?.items?.length ? null : sumCheck(h.lines as never, h.total, look?.paper?.sub ?? null, look?.paper?.tax ?? billTax));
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
	/** No items: only how much each one pays. */
	const solo = $derived(from === 'bill' && !bill?.items?.length);
	const person = (n: string) => (h.draft = h.draft.people.includes(n) ? S.removePerson(h.draft, n) : S.addPerson(h.draft, n));
	/** The item whose people are being picked. */
	let line = $state<number | null>(null);
	const row = $derived(S.rows(h.draft, h.lines).find((x) => x.line === line));
	const open = $derived(S.openRows(h.draft, h.lines));
	const nextOpen = $derived(open.find((x) => x.line !== line));
	// ---- save
	/** The bill or its payment has a split: this one takes its place. */
	const already = $derived(from === 'bill' && (Object.keys(bill?.assign ?? {}).length > 0 || !!store.transactions.find((t: any) => t.id === bill?.transactionId)?.split)); // eslint-disable-line @typescript-eslint/no-explicit-any
	let busy = $state(false);
	const why = $derived(
		!h.draft.people.length ? (solo ? (bill?.assignWhole ? '' : 'Add the people first.') : 'Tap an item, then who had it.')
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
			ok = !!(await (solo
				? store.assignReceipt(id, [], h.draft.people.length ? { ...h.draft.whole, people: h.draft.people } : null)
				: store.assignReceipt(id, picksOf(h.draft, bill), null, extrasOf(h.draft))));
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
		{#if pic && noPic}
			<button class="showpic" onclick={() => setNoPic(false)}><Icon name="eye" size={16} /> Show the photo</button>
		{:else if pic}
			<div class="pichead"><button class="hidepic" onclick={() => setNoPic(true)}><Icon name="eyeoff" size={16} /> Hide photo</button></div>
			<button class="pic" class:big={showPic} onclick={() => (showPic = !showPic)} aria-label={showPic ? 'Make the photo small' : 'Show the photo bigger'}><img src={pic} alt="The bill" /></button>
		{/if}
		{#if from === 'bill' && splits.at[id]}
			<p class="note" role="status">The full reading is here{odd.length ? `, and ${odd.length} of its items ${odd.length === 1 ? 'is' : 'are'} new or different` : ' with another total'}. Look at the split once, then save it.</p>
		{/if}

		<div class="people" role="group" aria-label="People in the split">
			{#each order as n (n)}
				<div class="person" style="--c:{color(n)}"><span class="av lg">{ini(n)}</span><span class="pn">{first(n)}</span><span class="pt">{r(totalOf(n))}</span></div>
			{/each}
			<button class="person add" onclick={() => (sheet = 'people')} aria-label="Add or remove people"><span class="av lg plus"><Icon name="plus" size={18} /></span><span class="pn">People</span></button>
		</div>

		{#if solo}
			{#if h.draft.people.length}<SplitHow whole={h.draft.whole ?? null} people={h.draft.people} paid={h.total} items={false} {color} onpick={(w) => (h.draft = S.setWhole(h.draft, w ?? { mode: 'equal', values: {} }))} />{/if}
		{:else}
		<section aria-label="Items">
			<div class="bar">
				<h2>Who had what?</h2>
				{#if h.draft.people.length}{#if open.length && open.length < h.lines.length}<Button small kind="quiet" onclick={() => (h.draft = S.restMine(h.draft))}>Rest is mine</Button>{/if}
					<Button small kind="quiet" onclick={() => (h.draft = S.setAll(h.draft, 'everyone'))}>All shared</Button>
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
							<button class="had" class:none={!t.people.length} onclick={() => (line = l.line)} aria-label="Who had {l.description}?">
								{#if t.people.length}{#each t.people as n (n)}<span class="tag" style="--c:{color(n)}"><i>{ini(n)}</i>{first(n)}</span>{/each}
									{#if t.people.length > 1}<small>{t.mode === 'even' ? `${r(l.amount / t.people.length)} each` : t.mode === 'percent' ? 'by %' : t.mode === 'amount' ? 'by ₹' : 'by pieces'}</small>{/if}
								{:else}<Icon name="users" size={16} /> Who had it?{/if}
							</button>
							{#if st?.lines[l.line]}<p class="hint">{st.lines[l.line]}</p>{/if}
						</li>
					{/if}
				{/each}
			</ul>
			{#if from === 'here'}<div class="more"><Button small kind="quiet" onclick={add}><Icon name="plus" size={16} /> Add an item</Button></div>{/if}
		</section>

		{/if}

		<div class="extras"><ExtrasHow extras={rest} tax={look?.paper?.tax ?? billTax} mode={h.draft.extras?.mode ?? 'equal'} people={res?.sharing?.length ?? 0} onpick={(m) => (h.draft = S.setExtras(h.draft, m))} /></div>

		{#if check}
			<details class="check" class:bad={!check.ok}>
				<summary><Icon name={check.ok ? 'check' : 'warning'} size={16} /> {check.ok ? 'The sums are right' : 'Check the sums'}</summary>
				<dl>
					{#each check.bad as b (b.line)}<div class="warn"><dt>{b.description}: count × rate is {r(b.want)}</dt><dd class="num">{r(b.got)}</dd></div>{/each}
					<div><dt>Items ({h.lines.length})</dt><dd class="num">{r(check.items)}</dd></div>
					{#if check.subOff != null}<div class:warn={Math.abs(check.subOff) >= 0.06}><dt>{Math.abs(check.subOff) < 0.06 ? 'Same as the bill\'s own sum ✓' : 'The bill\'s own sum is ' + r(check.items + check.subOff)}</dt><dd class="num">{Math.abs(check.subOff) < 0.06 ? '' : r(check.subOff)}</dd></div>{/if}
					{#if check.taxIn}<div><dt>Tax is in the prices (only shown)</dt><dd class="num">{r(look?.paper?.tax ?? billTax)}</dd></div>
					{:else if check.tax}<div><dt>+ Tax</dt><dd class="num">{r(check.tax)}</dd></div>{/if}
					{#if Math.abs(check.other) >= 0.01}<div class:warn={Math.abs(check.other) >= 1}><dt>{Math.abs(check.other) < 1 ? 'Rounding' : check.other > 0 ? 'Charges or an item not found' : 'Discount'}</dt><dd class="num">{check.other > 0 ? '+' : ''}{r(check.other)}</dd></div>{/if}
					<div class="total"><dt>= Total paid</dt><dd class="num">{r(check.total)}</dd></div>
				</dl>
			</details>
		{/if}

		<dl class="sums">
			{#if missing > 0}<div class="warn"><dt>Not found on the photo</dt><dd class="num">{r(missing)}</dd></div>{/if}
			{#if Math.abs(rest) >= 0.01}<div><dt>Items</dt><dd class="num">{r(sum)}</dd></div>
{/if}
			<div class="total"><dt>Total paid</dt><dd class="num"><InlineEdit kind="number" align="right" value={h.total} text={r(h.total)} label="Total paid" editable={from === 'here'} onsave={(v) => { if (v != null) h.total = Number(v); }} /></dd></div>
		</dl>
	{/if}
</main>

{#if from}
	<div class="dock">
		{#if why}<span class="hint">{why}</span>{:else}<span class="fig"><small>Your part</small><b class="num">{r(totalOf('You'))}</b></span>{/if}
		{#if solo && !h.draft.people.length && !bill?.assignWhole}<Button kind="main" onclick={() => (sheet = 'people')}>Add people</Button>
		{:else if !solo && (open.length || !h.draft.people.length)}<Button kind="main" onclick={() => (line = open[0]?.line as number ?? h.lines[0]?.line ?? null)}>Pick who had it</Button>
		{:else}<Ask when={already} text="The split that this payment has now is replaced." onyes={save}><Button kind="main" {busy} disabled={!!why || (!dirty && !!splits.at[id] && from === 'here')} onclick={save}>{solo && !h.draft.people.length ? 'Remove the split' : 'Save split'}</Button></Ask>{/if}
	</div>
{/if}
{#if row}
	<ItemPeople bind:draft={h.draft} {row} bad={st?.lines[row.line] ?? ''} gap={st?.left[row.line] ?? 0} {color} next={nextOpen} onnext={() => (line = nextOpen?.line as number)} onclose={() => (line = null)} />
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
	.name small { color: var(--dim-2); font-size: 13px; font-weight: 400; }
	.amt { flex: none; font-size: 15px; font-weight: 700; }
	.x { flex: none; display: grid; place-items: center; width: 44px; height: 44px; margin: -8px -12px -8px -8px; border: 0; background: none; color: var(--dim-3, var(--dim-2)); cursor: pointer; }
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
	.had { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; width: 100%; min-height: 44px; padding: 6px 0; text-align: left; color: var(--dim-1); }
	.had.none { color: var(--accent-text); font-size: 14px; font-weight: 600; }
	.had small { font-size: 12px; color: var(--dim-2); margin-left: auto; }
	.tag { display: inline-flex; align-items: center; gap: 6px; padding: 3px 10px 3px 3px; border-radius: 999px; background: color-mix(in srgb, var(--c) 20%, transparent); color: var(--fg); font-size: 13px; font-weight: 600; }
	.tag i { display: grid; place-items: center; min-width: 26px; height: 26px; padding: 0 4px; border-radius: 999px; background: var(--c); color: #fff; font-size: 10px; font-weight: 700; font-style: normal; }
	.extras { display: grid; gap: 8px; margin-top: 12px; }
	.pic { display: block; width: 100%; max-height: 9rem; overflow: hidden; border-radius: var(--r-lg); background: var(--raised); padding: 0; border: 0; cursor: zoom-in; margin-block-end: 0.75rem; }
	.pic img { width: 100%; height: 100%; max-height: 9rem; object-fit: cover; object-position: top; display: block; }
	.pic.big { max-height: none; cursor: zoom-out; }
	.pic.big img { max-height: 80vh; object-fit: contain; }
	.pichead { display: flex; justify-content: flex-end; }
	.hidepic, .showpic { display: inline-flex; align-items: center; gap: 6px; min-height: 36px; padding: 0 10px; border-radius: var(--r-md); color: var(--dim-1); font-size: 13px; font-weight: 600; }
	.showpic { margin-block-end: 0.5rem; }
	.check { margin-block: 0.75rem; padding: 10px 12px; border-radius: var(--r-lg); background: var(--raised); }
	.check summary { display: flex; align-items: center; gap: 6px; font-size: 14px; font-weight: 650; color: var(--credit); cursor: pointer; }
	.check.bad summary { color: var(--pending); }
	.check dl { margin: 8px 0 0; display: grid; gap: 4px; font-size: 13px; }
	.check dl div { display: flex; justify-content: space-between; gap: 8px; }
	.check dt { color: var(--dim-1); }
	.check dd { margin: 0; }
	.check .warn dt, .check .warn dd { color: var(--pending); }
	.check .total { border-top: 1px solid var(--hairline); padding-top: 4px; font-weight: 650; }
</style>
