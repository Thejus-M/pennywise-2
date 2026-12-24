<script lang="ts">
	// Pick the payment a bill was for: the same day first, nearest amount on top;
	// other days (up to 3 away) behind one button. Search reaches any payment.
	import { store, M } from '#lib/store.svelte.ts';
	import CatAvatar from '#lib/ui/CatAvatar.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import { kindOf } from './kinds.ts';
	import { dateNote, linkCandidates, notFetchedSince, takenFor, type Candidate } from './bill-list.ts';

	let { receipt, onpick, oncancel }: { receipt: any; onpick: (txnId: string) => void; oncancel: () => void } = $props();
	let q = $state('');
	let nearby = $state(false);

	const name = (t: any) => M.transactionDisplayName(t, store.merchantNames);
	const taken = $derived(takenFor(receipt, store.receiptsByTxn));
	const found = $derived(linkCandidates(receipt, store.transactions, taken));
	const fits = (c: Candidate) => c.diff < 0.5;
	// Nothing fits on the day itself: the days around it show at once.
	const showNear = $derived(nearby || !found.same.some((c) => fits(c) && !c.taken));
	const list = $derived.by<Candidate[]>(() => {
		const s = q.trim().toLowerCase().replace(/[₹,]/g, '');
		if (!s) return (showNear ? [...found.same, ...found.near] : found.same).slice(0, 24);
		return store.transactions
			.filter((t: any) => t.amount > 0 === !!kindOf(receipt).income && (name(t).toLowerCase().includes(s) || String(Math.abs(t.amount)).includes(s)))
			.slice(0, 24)
			.map((t: any) => ({ t, diff: Math.abs(Math.abs(t.amount) - Math.abs(Number(receipt.total) || 0)), days: null, taken: taken.has(t.id) }));
	});
	const stale = $derived(notFetchedSince(receipt.date, store.snap?.lastFetched ?? {}));
</script>

<section class="picker" aria-label="Link to a payment">
	<header>
		<h3>{kindOf(receipt).ask}</h3>
		<IconBtn icon="close" label="Close" tip="left" onclick={oncancel} />
	</header>
	<label class="search">
		<Icon name="search" size={16} />
		<input bind:value={q} placeholder="Payee or amount" aria-label="Search payments" onkeydown={(e) => { if (e.key === 'Escape') { e.stopPropagation(); if (q) q = ''; else oncancel(); } }} />
	</label>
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
						<span class="sub">{#if network}<NetworkMark {network} size={10} />{/if}<BankMark bank={c.t.bank} size={10} />••{c.t.last4} · {M.formatDate(c.t.date)}</span>
						{#if c.taken}<span class="tag">Has a bill already</span>
						{:else if fits(c) && !note}<span class="tag good"><Icon name="check" size={12} />Same amount and day</span>
						{:else if fits(c) || note}<span class="tag" class:day={!!note}>{[fits(c) ? 'Same amount' : '', note].filter(Boolean).join(', ')}</span>{/if}
					</span>
					<span class="num amt">{M.formatAmount(c.t)}</span>
				</button>
			</li>
		{:else}
			<li class="none">{q ? 'No payment matches that.' : 'No payment within 3 days of this bill. Search to find another one.'}</li>
		{/each}
	</ul>
	{#if !q && !showNear && found.near.length}
		<button class="near" onclick={() => (nearby = true)}><Icon name="calendar" size={15} /> Show {found.near.length} from the days around it</button>
	{/if}
</section>

<style>
	.picker { display: grid; gap: 8px; padding: 10px 10px 8px; border-radius: var(--r-lg); background: var(--surface); box-shadow: inset 0 0 0 1px var(--hairline); }
	header { display: flex; align-items: center; justify-content: space-between; padding-left: 6px; }
	h3 { margin: 0; font-size: 15px; font-weight: 700; }
	.search { display: flex; align-items: center; gap: 8px; height: 40px; padding: 0 12px; border-radius: var(--r-md); background: var(--raised); color: var(--dim-2); }
	.search:focus-within { box-shadow: inset 0 0 0 1px var(--accent); }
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
</style>
