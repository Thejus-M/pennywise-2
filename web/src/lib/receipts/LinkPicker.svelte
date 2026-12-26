<script lang="ts">
	// Pick the payment a bill was for. Everything counts from the bill's own date, however old the
	// bill is: the same amount first, then nearly the same amount, then the other payments of those
	// days, with more days on a press. A search looks in every month, the nearest to the bill first.
	// `short`: a few rows on a bill that waits, one tap links it.
	import { store, M } from '#lib/store.svelte.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import AccountMark from '#lib/ui/AccountMark.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import { kindOf } from './kinds.ts';
	import { AROUND, dateNote, linkCandidates, notFetchedSince, searchCandidates, takenFor, type Candidate } from './bill-list.ts';

	let { receipt, onpick, oncancel, short = false, not = '', onmore }: { receipt: any; onpick: (txnId: string) => void; oncancel?: () => void; short?: boolean; /** Already asked about. */ not?: string; onmore?: () => void } = $props();
	let q = $state('');
	let around = $state(AROUND[0]);
	let far = $state(false);

	/** With no date there is no day to be near to: only the amount says something. */
	const dated = $derived(!!(receipt.date || receipt.days));
	const around2 = $derived([...new Set([receipt.date, ...(receipt.days && !receipt.days.from ? [receipt.days.printed, receipt.days.photo] : [])].filter(Boolean))].map((d: string) => M.formatDate(d)).join(' and '));
	const name = (t: any) => M.transactionDisplayName(t, store.merchantNames);
	const taken = $derived(takenFor(receipt, store.receiptsByTxn));
	const found = $derived(linkCandidates(receipt, store.transactions, taken, store.today, around));
	const fits = (c: Candidate) => c.diff < 0.5;
	const sure = $derived(found.exact.filter((c) => !c.taken && c.t.id !== not));
	const s = $derived(q.trim().toLowerCase().replace(/[₹,]/g, ''));
	const free = (c: Candidate) => !c.taken && c.t.id !== not;
	type Group = { title: string; rows: Candidate[] };
	const groups = $derived.by<Group[]>(() => {
		const all: Group[] = short
			? [{ title: '', rows: sure.length || !dated ? sure.slice(0, 4) : [...found.alike, ...found.near].filter(free).slice(0, 3) }]
			: s
				? [{ title: '', rows: searchCandidates(receipt, store.transactions.filter((t: any) => t.amount > 0 === !!kindOf(receipt).income && (name(t).toLowerCase().includes(s) || String(Math.abs(t.amount)).includes(s))), taken, store.today) }]
				: [
						{ title: 'Same amount', rows: found.exact },
						{ title: 'Nearly the same amount', rows: found.alike },
						{ title: around2 ? `Around ${around2}` : 'The last days', rows: found.near },
						...(far ? [{ title: 'Same amount, months away', rows: found.far }] : [])
					];
		return all.filter((g) => g.rows.length);
	});
	/** The next step that shows more payments, not an empty one. */
	function widen() {
		const now = found.near.length;
		for (const n of AROUND.filter((x) => x > around)) {
			around = n;
			if (found.near.length > now) break;
		}
	}
	const stale = $derived(notFetchedSince(receipt.date, store.snap?.lastFetched ?? {}));
</script>

{#if !short || groups.length}
<section class="picker" class:short aria-label={short ? 'Payments that fit' : 'Link to a payment'}>
	<header>
		<h3>{!short ? kindOf(receipt).ask : not ? 'Or this one?' : sure.length > 1 ? `${sure.length} payments have this amount` : sure.length ? 'This payment has the same amount' : found.alike.some(free) ? 'Nearly the same amount' : 'Payments near this day'}</h3>
		{#if short}<button class="more" onclick={onmore}>Show more</button>{:else}<IconBtn icon="close" label="Close" tip="left" onclick={() => oncancel?.()} />{/if}
	</header>
	{#if !short}<label class="search">
		<Icon name="search" size={16} />
		<input bind:value={q} placeholder="Payee or amount" aria-label="Search payments" onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); if (q) q = ''; else oncancel?.(); } }} />
	</label>{/if}
	{#if stale.length && !q}
		<p class="warn"><Icon name="warning" size={15} /><span>{stale.join(', ')} not fetched since this bill, so its payment may not be here yet.</span></p>
	{/if}
	<ul>
		{#each groups as g (g.title)}
		{#if g.title}<li class="head">{g.title}</li>{/if}
		{#each g.rows as c (c.t.id)}
			{@const network = M.cardNetwork(c.t, store.cardOverviews)}
			{@const note = dateNote(receipt.date, c.t.date)}
			<li>
				<button class:fits={fits(c) && !c.taken} class:taken={c.taken} disabled={c.taken} onclick={() => onpick(c.t.id)}>
					<CatAvatar category={c.t.category} sub={c.t.subcategory} amount={c.t.amount} size={32} />
					<span class="info">
						<span class="name">{name(c.t)}</span>
						<span class="sub"><AccountMark card={c.t.accountType === 'credit'} bank={c.t.bank} last4={c.t.last4} {network} /> · {M.formatDate(c.t.date)}</span>
						{#if c.taken}<span class="tag">Has a bill already</span>
						{:else if fits(c) && !note}<span class="tag good"><Icon name="check" size={12} />Same amount and day</span>
						{:else if fits(c) || note}<span class="tag" class:day={!!note}>{[fits(c) ? 'Same amount' : '', note].filter(Boolean).join(', ')}</span>{/if}
					</span>
					<span class="num amt">{M.formatAmount(c.t)}</span>
				</button>
			</li>
		{/each}
		{:else}
			<li class="none">{q ? 'No payment matches that.' : `${found.far.length ? 'No payment near this bill' : 'No payment of this amount'}${dated ? ` within ${around} days` : ''}.${found.more || found.far.length ? ' Show more below, or search.' : ' Search by name or amount.'}`}</li>
		{/each}
	</ul>
	{#if !short && !q && found.more}
		<button class="near" onclick={widen}><Icon name="calendar" size={15} /> Show {found.more} more from the days around it</button>
	{/if}
	{#if !short && !q && !far && found.far.length}
		<button class="near" onclick={() => (far = true)}><Icon name="clock" size={15} /> Show {found.far.length} with this amount, months away</button>
	{/if}
</section>
{/if}

<style>
	.picker { display: grid; gap: 8px; padding: 10px 10px 8px; border-radius: var(--r-lg); background: var(--surface); box-shadow: inset 0 0 0 1px var(--hairline); }
	header { display: flex; align-items: center; justify-content: space-between; padding-left: 6px; }
	h3 { margin: 0; font-size: 15px; font-weight: 700; }
	.search { display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 12px; border-radius: var(--r-md); background: var(--raised); color: var(--dim-2); }
	.search:focus-within { box-shadow: inset 0 0 0 1px var(--accent); }
	.search input:focus-visible { outline: none; }
	.search input { flex: 1; min-width: 0; height: 100%; border: 0; background: none; font-size: 14px; color: var(--fg); }
	.warn { margin: 0; display: flex; gap: 8px; padding: 8px 10px; border-radius: var(--r-md); background: color-mix(in srgb, var(--pending) 12%, transparent); color: var(--pending); font-size: 13px; }
	ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 2px; max-height: 400px; overflow: auto; overscroll-behavior: contain; }
	li button { width: 100%; display: flex; align-items: center; gap: 11px; padding: 8px; border-radius: var(--r-md); text-align: left; }
	@media (hover: hover) { li button:hover:not(:disabled) { background: var(--fill-hover); } }
	li button.fits { background: var(--credit-container); }
	li button.taken { opacity: 0.45; }
	.info { flex: 1; min-width: 0; display: grid; gap: 1px; }
	.name { font-size: 14px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.sub { display: flex; align-items: center; gap: 4px; font-size: 12px; color: var(--dim-2); }
	.tag { display: inline-flex; align-items: center; gap: 4px; font-size: 12px; font-weight: 600; color: var(--dim-1); }
	.tag.good { color: var(--credit); }
	.tag.day { color: var(--pending); }
	.amt { font-size: 14px; font-weight: 700; white-space: nowrap; }
	.none { padding: 10px 8px; font-size: 13px; color: var(--dim-2); }
	.head { padding: 8px 8px 2px; font-size: 12px; font-weight: 700; color: var(--dim-2); }
	.near { justify-self: start; display: inline-flex; align-items: center; gap: 7px; min-height: 36px; padding: 0 12px; border-radius: var(--r-md); background: var(--chip); font-size: 13px; font-weight: 650; }
	@media (hover: hover) { .near:hover { background: var(--chip-hover); } }
	.more { min-height: 40px; padding: 0 8px; border: 0; background: none; color: var(--accent-text, var(--accent)); font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
</style>
