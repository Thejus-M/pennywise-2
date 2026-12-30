<script lang="ts">
	import { monthOf } from '#lib/format.ts';
	import { shiftYm, spentToDay } from '#lib/insights.ts';
	import FetchGlyph from '#lib/ui/FetchGlyph.svelte';
	// Phone: the month in one glance, then one chip per bank (the logo
	// fetches that bank). The fetch progress, QR and OTP live in the shell.
	import { store, M } from '#lib/store.svelte.ts';
	import Odometer from '#lib/ui/Odometer.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';

	const ms = $derived(store.monthSummary);
	const was = $derived(spentToDay(store.transactions, shiftYm(store.today.slice(0, 7), -1), Number(store.today.slice(8, 10))));
	const pace = $derived(was > 0 && ms.spent > 0 && !store.dataAge?.old && !store.partial ? Math.round(((ms.spent - was) / was) * 100) : null);
	const rupees = (n: number) => '₹' + M.formatGrouped(n);

	const balanceOf = (txdb: string) =>
		store.balances.filter((b: any) => b.bank === txdb && b.accountType !== 'credit');
	function chipText(b: any): string {
		const bal = balanceOf(b.txdb);
		if (bal.length > 0) return bal.map((x: any) => rupees(x.balance)).join(' · ');
		return 'no balance yet';
	}
	function tip(b: any): string {
		if (!b.installed) return `${b.label} is not installed yet. Open Settings → Banks.`;
		return b.login === 'qr' ? `Fetch ${b.label} (scan the QR)` : `Fetch ${b.label} (asks for the OTP)`;
	}
	// Every bank: one with cards only (no money in it) is a small pill, its logo and the refresh.
	const shown = $derived(store.banks.filter((b: any) => b.configured));
	const cardsOnly = (b: any) => !balanceOf(b.txdb).length && store.cardList.some((c: any) => c.bank === b.txdb);
</script>

<section class="top">
	<div class="hero">
		<a class="figures" href="/insights" onclick={() => (store.homeMonth = store.today.slice(0, 7))}>
			<span class="month">{monthOf(store.today)}</span>
			<span class="spent num"><Odometer value={ms.spent} /></span>
			<span class="sub"><span class="label">spent</span> · <span class="credit num">+<Odometer value={ms.income} /></span> in</span>
			{#if pace !== null}<span class="sub">{pace > 0 ? '+' : ''}{pace}% vs same day last month</span>{/if}
			{#if store.dataAge}<span class="sub" class:old={store.dataAge.old}>{store.dataAge.text}</span>{/if}
		</a>
		<button
			class="fetch-all"
			class:spin={store.anyFetching}
			class:ok={store.fetchOutcome?.ok === true}
			title={store.anyFetching ? 'Show the fetch' : 'Fetch all banks'}
			aria-label={store.anyFetching ? 'Show the fetch' : 'Fetch all banks'}
			disabled={store.offline}
			onclick={() => store.fetchOrShow()}
		>
			<FetchGlyph />
		</button>
	</div>

	{#if shown.length > 0}
		<div class="banks">
			{#each shown as b (b.id)}
				<button
					class="bank"
					class:loading={store.fetching(b.id)}
					class:small={cardsOnly(b)}
					title={tip(b)}
					aria-label={cardsOnly(b) ? `Fetch ${b.label} cards` : `Fetch ${b.label}, ${chipText(b)}`}
					disabled={store.fetching(b.id) || !b.installed || store.offline}
					onclick={() => store.startFetch(b.id)}
				>
					<BankMark bank={b.txdb} size={13} />
					{#if !cardsOnly(b)}<span>{#if chipText(b).startsWith('₹')}<span class="num">{chipText(b).split(' ')[0]}</span> {chipText(b).split(' ').slice(1).join(' ')}{:else}{chipText(b)}{/if}</span>{/if}
					{#if b.installed}<span class="go" class:spin={store.fetching(b.id)}><FetchGlyph /></span>{/if}
				</button>
			{/each}
		</div>
	{:else if !store.loading}
		<p class="none">No bank is set up. <a href="/settings/banks">Add a bank</a>.</p>
	{/if}
</section>

<style>
	.top {
		display: grid;
		gap: 12px;
	}
	.hero {
		display: flex;
		align-items: center;
		gap: 12px;
		padding: 18px 20px;
		border-radius: var(--radius-card);
		background: var(--surface);
	}
	.figures {
		flex: 1;
		display: grid;
		gap: 2px;
		min-width: 0;
		color: inherit;
		text-decoration: none;
	}
	.month {
		font-size: 14px;
		font-weight: 600;
		color: var(--dim-1);
	}
	.spent {
		font-size: 30px;
		font-weight: 700;
		line-height: 1.15;
	}
	.sub {
		font-size: 14px;
		color: var(--dim-2);
	}
	.fetch-all {
		width: 48px;
		height: 48px;
		flex: none;
		border-radius: var(--r-lg);
		background: var(--accent-container);
		color: var(--accent-text);
		display: grid;
		place-items: center;
	}
	.fetch-all :global(svg) {
		width: 22px;
		height: 22px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.spin :global(svg) {
		animation: spin 900ms linear infinite;
	}
	@keyframes spin {
		to {
			transform: rotate(1turn);
		}
	}
	.banks {
		display: flex;
		gap: 8px;
		overflow-x: auto;
		scrollbar-width: none;
		padding-bottom: 2px;
	}
	.bank {
		flex: none;
		display: inline-flex;
		align-items: center;
		gap: 8px;
		min-height: 44px;
		padding: 0 14px 0 10px;
		border-radius: 22px;
		background: var(--surface);
		font-size: 14px;
		color: var(--dim-1);
	}
	.go { display: grid; color: var(--accent-text); }
	.go :global(svg) { width: 14px; height: 14px; fill: none; stroke: currentColor; stroke-width: 2.4; stroke-linecap: round; stroke-linejoin: round; }
	.bank:disabled:not(.loading) .go { color: var(--dim-3); opacity: 0.6; }
	.old { color: var(--pending); }
	.bank.small { gap: 4px; padding-inline: 10px; }
	.bank.loading {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.none {
		margin: 0;
		color: var(--dim-2);
	}
	.none a {
		color: var(--accent-text);
	}
	.fetch-all.ok {
		background: color-mix(in srgb, var(--credit) 22%, var(--surface));
		color: var(--credit);
		transition: background-color var(--t-slow) var(--ease-out), color var(--t-slow) var(--ease-out);
	}
</style>
