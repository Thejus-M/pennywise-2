<!-- R14: a tour of every feature on the login page. Each card shows a small,
     made-up preview; "Try it" logs in to the demo vault and opens that screen. -->
<script lang="ts">
	import { Landmark, ListFilter, Users, Repeat, CreditCard, Tags, Receipt, ShieldCheck, EyeOff, ChartLine, Vault, Wallet } from '@lucide/svelte';
	import { buzz } from './haptics.ts';

	let { ontry, busy = false }: { ontry: (path: string) => void; busy?: boolean } = $props();

	type Row = [string, string, ('in' | 'out' | 'warn' | 'ok')?];
	const cards: { icon: typeof Landmark; title: string; text: string; path: string; rows: Row[] }[] = [
		{ icon: ChartLine, title: 'Where your money went', text: 'This month at a glance: in, spent, left, and your usual pace.', path: '/', rows: [['Spent in December', '₹30,663', 'out'], ['Came in', '₹72,000', 'in'], ['Left', '₹41,337']] },
		{ icon: Wallet, title: 'Safe to spend', text: 'What you can still spend this month, a month-end forecast, small leaks and your emergency fund.', path: '/plan', rows: [['Safe to spend', '₹39,088', 'ok'], ['A day', '₹1,861'], ['Chai Point', '₹600/month', 'warn']] },
		{ icon: Landmark, title: 'Wealth and tax', text: 'Net worth with your FD, EPF, PPF, gold and loans, this year’s income tax under both regimes, and tips from your own numbers.', path: '/wealth', rows: [['Net worth', '₹9.4L', 'ok'], ['New regime', 'lower', 'ok'], ['Personal loan', '14.5%', 'warn']] },
		{ icon: Landmark, title: 'Straight from your bank', text: 'Pennywise signs in to your bank and brings the payments in. No typing.', path: '/banks', rows: [['SBI savings', 'Fetched 2 min ago', 'ok'], ['New payments', '14'], ['Needs a look', '1', 'warn']] },
		{ icon: ListFilter, title: 'Find any payment', text: 'Search “1.5k swiggy”, filter by date or amount, select many with a long press.', path: '/txns', rows: [['UPI/Swiggy/order', '−₹412', 'out'], ['UPI/Chai Point', '−₹120', 'out'], ['NEFT/ACME/SALARY', '+₹72,000', 'in']] },
		{ icon: Users, title: 'Split with friends', text: 'Split a dinner. See who owes you, and mark it paid back.', path: '/people', rows: [['Asha', 'owes ₹1,500'], ['Rohan', 'owes ₹1,500'], ['Your part', '₹1,500']] },
		{ icon: Repeat, title: 'Bills that repeat', text: 'Rent, Netflix, recharges: what is due, what is late, what is paid.', path: '/recurring', rows: [['Rent', 'Paid 3 Dec', 'ok'], ['Claude Pro', 'Due Sat', 'warn'], ['Jio recharge', '₹299']] },
		{ icon: CreditCard, title: 'Credit card bills', text: 'Bill amount, minimum, due date. Part-paid and overdue are worked out for you.', path: '/cards', rows: [['Bill', '₹12,846'], ['Paid', '₹0'], ['Due', 'Overdue 5 days', 'warn']] },
		{ icon: Tags, title: 'Your categories', text: 'Ready-made Indian categories, or make your own with 129 icons.', path: '/categories', rows: [['Eating out', '₹3,782'], ['Groceries', '₹1,755'], ['Late-night snacks', 'new']] },
		{ icon: Receipt, title: 'Bill photos', text: 'Snap a receipt; it is read on your own computer and linked to the payment.', path: '/bills', rows: [['Demo Cafe', '₹99.50'], ['Tea × 1', '₹94.76'], ['GST', '₹4.74']] },
		{ icon: ShieldCheck, title: 'Check against the bank', text: 'When the balance matches the bank, lock the month so it stays right.', path: '/accounts', rows: [['Bank says', '₹1,90,783'], ['Pennywise has', '₹1,90,783', 'ok'], ['Checked up to', '30 Nov']] },
		{ icon: EyeOff, title: 'Hide the amounts', text: 'Press H, or one switch in Settings, before you show your screen.', path: '/settings', rows: [['Spent', '₹•••'], ['Left', '₹•••'], ['Card bill', '₹•••']] },
		{ icon: Vault, title: 'Private by design', text: 'Each person has their own encrypted vault. Not even the server owner can read it.', path: '/security', rows: [['Encryption', 'SQLCipher', 'ok'], ['Password check', 'Argon2'], ['2-step login', 'On', 'ok']] }
	];

	let track: HTMLDivElement;
	let at = $state(0);
	function onscroll() {
		const w = track.clientWidth;
		const n = Math.round(track.scrollLeft / (w * 0.86));
		if (n !== at) {
			at = n;
			buzz('tap');
		}
	}
	function go(i: number) {
		track.scrollTo({ left: i * track.clientWidth * 0.86, behavior: 'smooth' });
	}
</script>

<section class="tour" aria-label="What Pennywise does">
	<h2>See it first</h2>
	<div class="track" bind:this={track} {onscroll}>
		{#each cards as c, i (c.title)}
			{@const I = c.icon}
			<article class="card" aria-roledescription="slide" aria-label="{i + 1} of {cards.length}: {c.title}">
				<div class="head"><span class="ic"><I size={22} strokeWidth={1.8} /></span><h3>{c.title}</h3></div>
				<p>{c.text}</p>
				<ul class="mock" aria-hidden="true">
					{#each c.rows as [a, b, tone] (a)}
						<li><span>{a}</span><b class={tone ? `t-${tone}` : ''}>{b}</b></li>
					{/each}
				</ul>
				<button type="button" class="try" disabled={busy} onclick={() => ontry(c.path)}>Try it in the demo</button>
			</article>
		{/each}
	</div>
	<div class="dots">
		{#each cards as c, i (c.title)}
			<button type="button" aria-label="Show {c.title}" aria-current={i === at} onclick={() => go(i)}></button>
		{/each}
	</div>
</section>

<style>
	.tour {
		margin-top: var(--s-5);
		min-width: 0;
		max-width: 100%;
	}
	h2 {
		font-size: var(--t-md);
		color: var(--muted);
		margin: 0 0 var(--s-2);
	}
	.track {
		min-width: 0;
		width: 100%;
		display: flex;
		gap: var(--s-3);
		overflow-x: auto;
		scroll-snap-type: x mandatory;
		scrollbar-width: none;
		padding-bottom: var(--s-2);
	}
	.track::-webkit-scrollbar {
		display: none;
	}
	.card {
		flex: 0 0 86%;
		scroll-snap-align: start;
		background: var(--surface);
		border-radius: 20px;
		padding: var(--s-4);
		display: flex;
		flex-direction: column;
		gap: var(--s-2);
	}
	.head {
		display: flex;
		align-items: center;
		gap: var(--s-2);
	}
	.ic {
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		border-radius: 50%;
		background: var(--bg);
		color: var(--accent-ink);
		flex: none;
	}
	h3 {
		margin: 0;
		font-size: var(--t-row);
	}
	p {
		margin: 0;
		color: var(--muted);
		font-size: var(--t-sm);
		min-height: 3.6em;
	}
	.mock {
		list-style: none;
		margin: 0;
		padding: var(--s-2) var(--s-3);
		background: var(--bg);
		border-radius: 14px;
	}
	.mock li {
		display: flex;
		justify-content: space-between;
		gap: var(--s-2);
		padding: 6px 0;
		font-size: var(--t-sm);
	}
	.mock li + li {
		border-top: 1px solid var(--line);
	}
	.mock b {
		font-variant-numeric: tabular-nums;
	}
	.t-in,
	.t-ok {
		color: var(--in);
	}
	.t-out {
		color: var(--out);
	}
	.t-warn {
		color: var(--accent-ink);
	}
	.try {
		margin-top: auto;
		min-height: 44px;
		border-radius: 999px;
		background: var(--accent);
		color: var(--on-accent);
		font-weight: 650;
	}
	.dots {
		display: flex;
		justify-content: center;
		gap: 2px;
	}
	.dots button {
		width: 24px;
		height: 24px;
		padding: 0;
		background: none;
		display: grid;
		place-items: center;
	}
	.dots button::after {
		content: '';
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--line);
		transition: width 0.2s, background 0.2s;
	}
	.dots button[aria-current='true']::after {
		width: 18px;
		border-radius: 4px;
		background: var(--accent);
	}
	@media (prefers-reduced-motion: reduce) {
		.dots button::after {
			transition: none;
		}
	}
</style>
