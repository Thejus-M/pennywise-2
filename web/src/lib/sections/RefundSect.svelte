<script lang="ts">
	// Refunds for one row (txdb refunds; the same commands as the widget).
	// A purchase: the credits that refunded it, "Expect a refund", and "Link a refund".
	// A credit: the purchase it refunds, or "This is a refund of…", "Not a refund", "Allow auto-link".
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { store, M } from '#lib/store.svelte.ts';
	import { openTransaction } from '#lib/open.ts';

	let { t }: { t: any } = $props();
	const isCredit = $derived(t.amount > 0);
	const byId = (id: string) => store.transactions.find((x: any) => x.id === id) ?? null;
	const nameOf = (x: any) => M.transactionDisplayName(x, store.merchantNames);
	const r = (n: number) => '₹' + M.formatGrouped(Math.abs(Number(n) || 0));
	const day = (iso: string) => M.formatShortDate(iso);
	const dayDiff = (a: string, b: string) => (new Date(a).getTime() - new Date(b).getTime()) / 86_400_000;
	const cashew = $derived(store.developer && !!store.modules?.cashew);

	// purchase side
	const refunds = $derived<any[]>((t.refundedBy ?? []).map(byId).filter(Boolean));
	const expected = $derived(t.refundState === 'pending');
	// credit side
	const original = $derived(isCredit && t.refundOf ? byId(t.refundOf) : null);
	const linked = $derived(isCredit && t.refundOf !== undefined);

	let picking = $state(false);
	let asking = $state(false);
	// candidates: for a purchase, credits up to 120 days after; for a credit, purchases up to 180 days before.
	// The same name first, then the closest amount.
	const candidates = $derived.by(() => {
		if (!picking) return [];
		const nm = nameOf(t).toLowerCase();
		// a credit that paid back a split share is a friend paying you, not a refund
		const repaid = new Set<string>();
		for (const x of store.transactions) for (const p of x.split?.people ?? []) if (p.settledBy) repaid.add(p.settledBy);
		return store.transactions
			.filter((x: any) =>
				isCredit
					? x.amount < 0 && !x.transferId && dayDiff(t.date, x.date) >= 0 && dayDiff(t.date, x.date) <= 180 && x.refundState !== 'full'
					: x.amount > 0 && !x.transferId && x.refundOf === undefined && !repaid.has(x.id) && x.category !== 'Friend Settlement' && dayDiff(x.date, t.date) >= 0 && dayDiff(x.date, t.date) <= 120
			)
			.map((x: any) => ({ x, same: nameOf(x).toLowerCase() === nm, diff: Math.abs(Math.abs(x.amount) - Math.abs(t.amount)) }))
			.sort((a: any, b: any) => Number(b.same) - Number(a.same) || a.diff - b.diff)
			.slice(0, 8);
	});
	function pick(x: any) {
		if (isCredit) store.linkRefund(t.id, x.id);
		else store.linkRefund(x.id, t.id);
		picking = false;
		asking = false;
	}
</script>

{#snippet picker()}
	{#if picking}
		<p class="dim3 sm">{isCredit ? 'Which purchase did this money come back for?' : 'Which credit is the money that came back?'}</p>
		{#if candidates.length === 0}<p class="dim3 sm">Nothing fits in the dates around it.</p>{/if}
		<ul class="lst pick">
			{#each candidates as c (c.x.id)}
				<li>
					<button class="go" class:same={c.same} onclick={() => pick(c.x)}>
						{nameOf(c.x)} <span class="dim3">{day(c.x.date)}{c.diff < 0.5 ? ' · same amount' : ''}</span>
					</button>
					<span class="num">{r(c.x.amount)}</span>
				</li>
			{/each}
		</ul>
		<button class="link" onclick={() => { picking = false; asking = false; }}>Cancel</button>
	{/if}
{/snippet}

{#if !t.transferId && !t.transferSelf}
	{#if !isCredit && refunds.length}
		<!-- money came back for this purchase -->
		<div class="sect refund">
			<div class="sect-head"><span class="lbl">{t.refundState === 'full' ? 'Refunded' : 'Partly refunded'}</span></div>
			<ul class="lst">
				{#each refunds as c (c.id)}
					<li>
						<button class="go" onclick={() => openTransaction(c.id)}>↩ {nameOf(c)} <span class="dim3">{day(c.date)}</span></button>
						<span class="num ok">+{r(c.amount)}</span>
						<button class="link sm" title="This credit is not the refund of this purchase" onclick={() => store.unlinkRefund(c.id)}>Unlink</button>
					</li>
				{/each}
			</ul>
			{#if t.refundState !== 'full'}<p class="dim3 sm">{r(t.refundedAmount)} of {r(t.amount)} back · <button class="link" onclick={() => (picking = true)}>Add another credit</button></p>{/if}
			{@render picker()}
		</div>
	{:else if !isCredit && expected}
		<div class="sect refund">
			<div class="sect-head"><span class="lbl">Waiting for a refund</span></div>
			<p class="pend">The money is not back yet. It is linked here when it comes.</p>
			<p class="acts-line">
				<button class="link" onclick={() => (picking = true)}>It came back: pick the credit</button>
				<button class="link quiet" onclick={() => store.unexpectRefund(t.id)}>Stop waiting</button>
			</p>
			{@render picker()}
		</div>
	{:else if isCredit && t.refundMaybe}
		{@const p = byId(t.refundMaybe)}
		<div class="sect refund">
			<div class="sect-head"><span class="lbl">Is this money back?</span></div>
			{#if p}<p>It fits <button class="go" onclick={() => openTransaction(p.id)}>{nameOf(p)} <span class="dim3">{day(p.date)} · {r(p.amount)}</span></button></p>{/if}
			<p class="acts-line">
				<button class="link" onclick={() => store.confirmRefund(t.id)}>Yes</button>
				<button class="link quiet" onclick={() => store.markNotRefund(t.id)}>No</button>
			</p>
		</div>
	{:else if isCredit && linked}
		<div class="sect refund">
			<div class="sect-head"><span class="lbl">Refund</span></div>
			<p>
				{#if original}↩ Money back for <button class="go" onclick={() => openTransaction(original.id)}>{nameOf(original)} <span class="dim3">{day(original.date)} · {r(original.amount)}</span></button>
				{:else}↩ Money back for a purchase that is not in the data{/if}
			</p>
			<p class="acts-line">
				<button class="link quiet" onclick={() => store.unlinkRefund(t.id)}>Unlink</button>
				<button class="link quiet" onclick={() => store.markNotRefund(t.id)}>It is not a refund</button>
			</p>
			{#if cashew}
				<div class="mode" role="group" aria-label="In Cashew as">
					<span class="dim3 sm">In Cashew as</span>
					{#each [['income', 'Income'], ['skip', 'Skip both'], ['lent', 'Lent back']] as [m, label] (m)}
						<button class:on={t.refundMode === m} onclick={() => store.setRefundMode(t.id, m as any)}>{label}</button>
					{/each}
				</div>
			{/if}
		</div>
	{:else}
		<!-- nothing yet: one quiet question -->
		<div class="ask">
			{#if !asking}
				<button class="link quiet" onclick={() => (asking = true)}>{isCredit ? 'Is this a refund?' : 'Got money back for this?'}</button>
			{:else if !picking}
				<span class="q">{isCredit ? 'Is this money back for a purchase?' : 'Did you get money back for this?'}</span>
				<button class="link" onclick={() => (picking = true)}>{isCredit ? 'Yes, pick the purchase' : 'Yes, pick the credit'}</button>
				{#if isCredit}
					{#if t.refundNot}<button class="link quiet" onclick={() => { store.allowRefund(t.id); asking = false; }}>Find it by itself again</button>{/if}
				{:else}
					<button class="link" onclick={() => { store.expectRefund(t.id); asking = false; }}>Not yet, I am waiting for it</button>
				{/if}
				<button class="link quiet" onclick={() => (asking = false)}>Cancel</button>
			{/if}
			{@render picker()}
		</div>
	{/if}
{/if}

<style>
	.sect { display: grid; grid-template-columns: minmax(0, 1fr); min-width: 0; gap: 6px; margin: 10px 0 0; padding-top: 10px; border-top: 1px solid var(--sep); }
	.sect-head { display: flex; align-items: center; justify-content: space-between; gap: 10px; }
	.lbl { font-size: 12px; font-weight: 700; color: var(--dim-2); }
	.link { justify-self: start; border: 0; background: none; padding: 0; color: var(--accent); font: inherit; font-weight: 700; font-size: var(--fs-caption); cursor: pointer; }
	.dim3 { color: var(--dim-3); }
	.lst { list-style: none; margin: 4px 0; padding: 0; }
	.lst li { display: grid; grid-template-columns: minmax(0, 1fr) auto auto; align-items: center; gap: 8px; min-height: 34px; border-top: 1px solid var(--sep); }
	.pick li { grid-template-columns: minmax(0, 1fr) auto; }
	.go { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; border: 0; background: none; padding: 0; color: var(--fg); font: inherit; font-size: 13px; text-align: left; cursor: pointer; }
	@media (hover: hover) { .go:hover { color: var(--accent-text); } }
	.go.same { font-weight: 600; }
	.ok { color: var(--credit); }
	.sm { font-size: 12px; }
	.pend { color: var(--pending); font-size: 13px; }
	.mode { display: flex; flex-wrap: wrap; align-items: center; gap: 6px; margin-top: 6px; }
	.mode button { height: 26px; padding: 0 10px; border: 0; border-radius: var(--r-sm); background: var(--chip); color: var(--dim-1); font: inherit; font-size: 12px; cursor: pointer; }
	.mode button.on { background: var(--accent-container); color: var(--accent-text); }
	.ask { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 14px; margin: 10px 0 0; padding-top: 10px; border-top: 1px solid var(--sep); }
	.ask > .lst, .ask > p { flex-basis: 100%; }
	.q { font-size: 13px; color: var(--fg); flex-basis: 100%; }
	.link.quiet { color: var(--dim-2); font-weight: 600; }
	@media (hover: hover) { .link.quiet:hover { color: var(--accent); } }
	.acts-line { display: flex; flex-wrap: wrap; gap: 4px 14px; margin: 4px 0; }
	p { margin: 4px 0; font-size: 13px; }
</style>
