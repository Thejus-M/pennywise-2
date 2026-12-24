<script lang="ts">
	import { slide } from 'svelte/transition';
	// Every bank account and card in one table, with when it was fetched
	// and a fetch button per bank.
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { ago, freshnessText } from '#lib/insights.ts';
	import { press, quintOut } from '#lib/motion.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';

	const r = (n: number) => '₹' + M.formatGrouped(n);
	const shown = $derived(store.banks.filter((b: any) => b.configured));
	const rowsOf = (b: any) => [
		...store.balances
			.filter((x: any) => x.bank === b.txdb && x.accountType !== 'credit')
			.map((x: any) => ({ id: x.accountId, kind: 'Savings', last4: x.last4, network: '', value: r(x.balance), tone: '' })),
		...store.cardList
			.filter((c: any) => c.bank === b.txdb)
			.map((c: any) => {
				const p = M.billParts(c);
				const owed = c.p2?.owed ?? 0;
				return {
					id: c.accountId,
					kind: 'Card',
					last4: c.last4,
					network: c.network,
					// What the card owes in all, as the bank says it; red while a bill is to pay.
					value: Math.abs(owed) >= 0.005 ? r(Math.abs(owed)) : 'nothing owed',
					tone: owed < 0 ? 'credit' : p.payNow > 0 ? 'debit' : ''
				};
			})
	];
	// AN8: an account row opens to show its last three transactions.
	let openAcc = $state<string | null>(null);
	const lastRows = (id: string) => store.transactions.filter((t: any) => t.accountId === id).slice(0, 3);
	function openRow(id: string) {
		store.clearFilters();
		store.openId = id;
		goto('/transactions');
	}
	const total = $derived(store.balances.filter((x: any) => x.accountType !== 'credit').reduce((s: number, x: any) => s + (x.balance || 0), 0));
</script>

<section class="card" aria-labelledby="acc-title">
	<h2 class="card-title" id="acc-title">
		<span>Accounts <span class="sub">· <span class="num">{r(total)}</span> cash</span></span>
		<a class="hit" href="/accounts">Manage</a>
	</h2>
	{#if shown.length === 0}
		<p class="empty">No bank set up yet. <a href="/settings/banks">Add one in Settings</a>.</p>
	{:else}
		<table class="tbl">
			<thead><tr><th>Bank</th><th>Account</th><th class="r">Balance<span class="roomy">{' or owed'}</span></th><th class="r"><span class="wide-only">Fetched</span></th><th></th></tr></thead>
			<tbody>
				{#each shown as b (b.id)}
					{@const f = store.freshOf(b)}
					{@const rows = rowsOf(b)}
					{#each rows.length ? rows : [{ id: b.id, kind: '–', last4: '', network: '', value: '–', tone: '' }] as a, i (a.id)}
						<tr>
							<td>{#if i === 0}<span class="bank"><BankMark bank={b.txdb} size={12} />{b.label}</span>{/if}</td>
							<td class="sub">
								{#if a.last4}
									<button class="acc" aria-expanded={openAcc === a.id} title="Show the last three transactions" onclick={() => (openAcc = openAcc === a.id ? null : a.id)}>
										{#if a.network}<span class="net"><NetworkMark network={a.network} size={11} /></span>{/if}{a.kind} <span class="nw">••{a.last4}<span class="chev" class:on={openAcc === a.id}>›</span></span>
									</button>
								{:else}{a.kind}{/if}
							</td>
							<td class="r" class:debit={a.tone === 'debit'} class:credit={a.tone === 'credit'}>
								{#if a.value.startsWith('₹')}<span class="num">{a.value}</span>{#if a.kind === 'Card'}<span class="sub gap">{a.tone === 'credit' ? 'credit' : 'owed'}</span>{/if}{:else}{a.value}{/if}
							</td>
							<td class="r sub">{#if i === 0}<span class="dot {f}" title={freshnessText[f]} aria-label={freshnessText[f]}></span><span class="wide-only">{store.running === b.id ? 'now' : ago(store.lastFetched[b.txdb], store.now)}</span>{/if}</td>
							<td class="r">
								{#if i === 0}
									<button
										class="go hit"
										class:spin={store.running === b.id}
										disabled={!!store.running || !b.installed || store.offline}
										aria-label="Fetch {b.label}"
										title="Fetch {b.label}"
										use:press
										onclick={() => store.startFetch(b.id)}
									>
										<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5" /></svg>
									</button>
								{/if}
							</td>
						</tr>
						{#if openAcc === a.id}
							<tr class="last">
								<td></td>
								<td colspan="4">
									<div transition:slide={{ duration: 260, easing: quintOut }}>
									{#each lastRows(a.id) as t, i (t.id)}
										<button class="mini stagger-in" style="--i: {i + 1}" onclick={() => openRow(t.id)}>
											<span class="d">{M.formatDate(t.date)}</span>
											<span class="n">{M.transactionDisplayName(t, store.merchantNames)}</span>
											<span class="num" class:debit={t.amount < 0} class:credit={t.amount > 0}>{M.formatAmount(t)}</span>
										</button>
									{:else}
										<span class="sub">No transactions yet.</span>
									{/each}
									</div>
								</td>
							</tr>
						{/if}
					{/each}
				{/each}
			</tbody>
		</table>
	{/if}
</section>

<style>
	.net {
		display: inline-block;
		vertical-align: middle;
		margin-right: 6px;
	}
	.bank {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		font-weight: 650;
	}
	.sub {
		color: var(--dim-2);
		font-weight: 500;
	}
	.gap {
		margin-left: 4px;
	}
	.dot {
		display: inline-block;
		width: 7px;
		height: 7px;
		margin-right: 6px;
		border-radius: 50%;
		background: var(--credit);
		vertical-align: 1px;
	}
	.dot.stale,
	.dot.never {
		background: var(--dim-4);
	}
	.dot.failed,
	.dot.mismatch {
		background: var(--debit);
	}
	.go {
		width: 26px;
		height: 26px;
		border-radius: var(--r-sm);
		display: inline-grid;
		place-items: center;
		color: var(--dim-1);
		vertical-align: middle;
	}
	.go:hover:not(:disabled) {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.go:disabled:not(.spin) {
		opacity: 0.35;
	}
	.go svg {
		width: 15px;
		height: 15px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	/* Anticipation: a short wind-back before the spin. */
	.spin svg {
		animation:
			windup 160ms var(--ease-in) both,
			spin 900ms linear 160ms infinite;
	}
	@keyframes windup {
		to {
			transform: rotate(-25deg);
		}
	}
	@keyframes spin {
		from {
			transform: rotate(-25deg);
		}
		to {
			transform: rotate(335deg);
		}
	}
	@media (max-width: 899px) {
		.wide-only {
			display: none;
		}
		.go {
			width: 40px;
			height: 40px;
		}
	}
	.acc {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		padding: 0;
		background: none;
		border: 0;
		color: inherit;
		font: inherit;
		cursor: pointer;
	}
	.acc:hover {
		color: var(--fg);
	}
	.chev {
		display: inline-block;
		transition: transform var(--t-fast) var(--ease-out);
		color: var(--dim-3);
	}
	.chev.on {
		transform: rotate(90deg);
	}
	.last td {
		height: auto;
		padding-top: 2px;
		padding-bottom: 6px;
	}
	.mini {
		display: grid;
		grid-template-columns: 56px minmax(0, 1fr) auto;
		gap: 8px;
		width: 100%;
		padding: 4px 6px;
		border-radius: var(--r-sm);
		background: none;
		border: 0;
		text-align: left;
		font-size: 12px;
		color: var(--dim-1);
	}
	.mini:hover {
		background: var(--fill-hover);
	}
	.mini .d {
		color: var(--dim-3);
	}
	.mini .n {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	@media (max-width: 899px) {
		.acc,
		.mini {
			min-height: 40px;
		}
	}
	/* A 360 px phone (QA R2-4): a shorter head, tighter cells, and the
	   account name may break before the number. */
	@media (max-width: 420px) {
		.roomy {
			display: none;
		}
		.tbl td,
		.tbl th {
			padding-left: 5px;
			padding-right: 5px;
		}
		.nw {
			white-space: nowrap;
		}
		.acc {
			white-space: normal;
			text-align: left;
			flex-wrap: wrap;
			column-gap: 4px;
			row-gap: 0;
		}
	}
	.empty a {
		color: var(--accent-text);
	}
	/* The tap area of the button stays 44 px (.hit). */
	@media (max-width: 340px) {
		.go {
			width: 32px;
		}
	}
	/* Narrow phone: "owed" goes under its amount and the refresh button takes no extra width. */
	@media (max-width: 379px) {
		.tbl :global(td),
		.tbl :global(th) {
			padding-inline: 3px;
		}
		.sub.gap {
			display: block;
			margin: 0;
		}
	}
</style>
