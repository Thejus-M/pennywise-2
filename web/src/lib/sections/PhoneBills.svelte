<script lang="ts">
	import Money from '#lib/ui/Money.svelte';
	// Phone: card bills as a short list (the desktop shows a table).
	import { store, M } from '#lib/store.svelte.ts';
	import { tidy, billView, differenceText } from '#lib/bills.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';

	const r = (n: number) => '₹' + M.formatGrouped(n);
	// Parts that stay whole when the line wraps; a due day within 60 days needs no year.
	const parts = (line: string) => tidy(line).replace(/(\d\d-[A-Z][a-z]{2})-\d\d(?= \((\d+)d\))/, (m: string, d: string, n: string) => (Number(n) < 60 ? d : m)).split(' · ');
	const tone = (t: string) => (t === 'debit' ? 'var(--debit)' : t === 'credit' ? 'var(--credit)' : t === 'pending' ? 'var(--pending)' : 'var(--fg)');
</script>

{#if store.cardList.length > 0}
	<section class="card" aria-labelledby="pb-title">
		<h2 class="card-title" id="pb-title">
			<span>Bills · <span class="num" class:debit={store.billsDue > 0}>{store.billsUnknown ? '–' : r(store.billsDue)}</span> to pay</span>
			<a class="hit" href="/bills">Details</a>
		</h2>
		<ul>
			{#each store.cardList as c (c.last4)}
				{@const v = billView(c, M.isBillPaid(c, store.bills[c.last4]), store.today)}
				<li>
					<a href="/bills">
						<span class="logo">{#if c.network}<NetworkMark network={c.network} size={14} />{:else}<BankMark bank={c.bank} size={14} />{/if}</span>
						<span class="info"><b class="cardname">{c.bank} ••{c.last4}</b><span class="sub">{#each parts(v.line2) as p, i (i)}{#if i}{' · '}{/if}<span class="part"><Money text={p} /></span>{/each}</span>{#if differenceText(c)}<span class="sub differs">does not add up to the bank</span>{/if}</span>
						<span class="right">
							<span class="num amt" style="color: {tone(v.bill.tone)}">{v.bill.text}</span>
							<span class="pill" style="--t: {tone(v.pillTone)}">{v.pill.toLowerCase()}</span>
						</span>
					</a>
				</li>
			{/each}
		</ul>
	</section>
{/if}

<style>
	.card {
		padding: 16px 20px;
		border-radius: var(--radius-card);
	}
	.card-title {
		font-size: 15px;
		color: var(--fg);
	}
	.part { white-space: nowrap; }
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
	}
	li a {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 56px;
		text-decoration: none;
		color: inherit;
		border-top: 1px solid var(--sep);
	}
	li:first-child a {
		border-top: 0;
	}
	.logo {
		width: 36px;
		height: 36px;
		border-radius: var(--r-md);
		background: var(--raised);
		display: grid;
		place-items: center;
		flex: none;
	}
	.cardname {
		display: flex;
		align-items: center;
		gap: 6px;
	}
	.info {
		flex: 1;
		min-width: 0;
		display: grid;
		font-size: 14px;
	}
	.sub {
		font-size: 12px;
		color: var(--dim-2);
		text-wrap: balance;
	}
	.sub.differs {
		color: var(--pending);
	}
	.right {
		display: grid;
		justify-items: end;
		gap: 2px;
	}
	.amt {
		font-weight: 700;
	}
	.pill {
		font-size: 11px;
		font-weight: 700;
		padding: 1px 7px;
		border-radius: var(--r-sm);
		color: var(--t);
		background: color-mix(in srgb, var(--t) 15%, transparent);
	}
</style>
