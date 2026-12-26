<script lang="ts">
	// Pick the payment a bill was for: the same amount first, within three months; then
	// the other payments of that day; the days around it behind one button. Older ones,
	// in the list and in a search, show after a press on "Show older". `short`: a few rows on a bill that waits, one tap links it.
	import { store, M } from '#lib/store.svelte.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import AccountMark from '#lib/ui/AccountMark.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import { kindOf } from './kinds.ts';
	import { dateNote, isRecent, linkCandidates, notFetchedSince, takenFor, type Candidate } from './bill-list.ts';

	let { receipt, onpick, oncancel, short = false, not = '', onmore }: { receipt: any; onpick: (txnId: string) => void; oncancel?: () => void; short?: boolean; /** Already asked about. */ not?: string; onmore?: () => void } = $props();
	let q = $state('');
	let nearby = $state(false);
	let old = $state(false);

	const name = (t: any) => M.transactionDisplayName(t, store.merchantNames);
	const taken = $derived(takenFor(receipt, store.receiptsByTxn));
	const found = $derived(linkCandidates(receipt, store.transactions, taken, store.today));
	const fits = (c: Candidate) => c.diff < 0.5;
	const sure = $derived(found.exact.filter((c) => !c.taken && c.t.id !== not));
	// Nothing fits: the days around it show at once.
	const showNear = $derived(nearby || (!sure.length && !found.same.length));
	const s = $derived(q.trim().toLowerCase().replace(/[₹,]/g, ''));
	/** What the search finds: within three months, and older. */
	const hits = $derived.by(() => {
		const all = s ? store.transactions.filter((t: any) => t.amount > 0 === !!kindOf(receipt).income && (name(t).toLowerCase().includes(s) || String(Math.abs(t.amount)).includes(s))) : [];
		return { recent: all.filter((t: any) => isRecent(receipt, t, store.today)), older: all.filter((t: any) => !isRecent(receipt, t, store.today)) };
	});
	const hidden = $derived(old ? 0 : s ? hits.older.length : found.older.length);
	const list = $derived.by<Candidate[]>(() => {
		if (short) return (sure.length ? sure : [...found.same, ...found.near].filter((c) => !c.taken && c.t.id !== not)).slice(0, sure.length ? 4 : 3);
		if (!s) return [...found.exact, ...found.same, ...(showNear ? found.near : []), ...(old ? found.older : [])].slice(0, 60);
		return [...hits.recent.slice(0, 24), ...(old ? hits.older.slice(0, 40) : [])]
			.map((t: any) => ({ t, diff: Math.abs(Math.abs(t.amount) - Math.abs(Number(receipt.total) || 0)), days: null, taken: taken.has(t.id) }));
	});
	const stale = $derived(notFetchedSince(receipt.date, store.snap?.lastFetched ?? {}));
</script>

{#if !short || list.length}
<section class="picker" class:short aria-label={short ? 'Payments that fit' : 'Link to a payment'}>
	<header>
		<h3>{!short ? kindOf(receipt).ask : not ? 'Or this one?' : sure.length > 1 ? `${sure.length} payments have this amount` : sure.length ? 'This payment has the same amount' : 'Payments near this day'}</h3>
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
		{#each list as c (c.t.id)}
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
		{:else}
			<li class="none">{q ? `No payment ${old ? '' : 'of these 3 months '}matches that.` : 'No payment of this amount, and none within 5 days of this bill. Search to find another one.'}</li>
		{/each}
	</ul>
	{#if !short && !q && !showNear && found.near.length}
		<button class="near" onclick={() => (nearby = true)}><Icon name="calendar" size={15} /> Show {found.near.length} from the days around it</button>
	{/if}
	{#if !short && hidden}
		<button class="near" onclick={() => (old = true)}><Icon name="clock" size={15} /> Show {hidden > 40 ? '' : hidden + ' '}older {hidden === 1 ? 'payment' : 'payments'}</button>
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
	.near { justify-self: start; display: inline-flex; align-items: center; gap: 7px; min-height: 36px; padding: 0 12px; border-radius: var(--r-md); background: var(--chip); font-size: 13px; font-weight: 650; }
	@media (hover: hover) { .near:hover { background: var(--chip-hover); } }
	.more { min-height: 40px; padding: 0 8px; border: 0; background: none; color: var(--accent-text, var(--accent)); font: inherit; font-size: 13px; font-weight: 600; cursor: pointer; }
</style>
