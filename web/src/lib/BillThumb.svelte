<!-- A bill as one row: the photo, the shop, the total, where it stands. -->
<script lang="ts">
	import { photoUrl, type Bill } from './bills.ts';
	import { dayLabel } from './dates.ts';
	import { inr } from './money.ts';

	let { bill, onopen }: { bill: Bill; onopen: () => void } = $props();

	const status = $derived.by(() => {
		if (bill.state === 'reading') return { text: 'Reading…', warn: false };
		if (bill.state === 'failed') return { text: 'Could not read it', warn: true };
		if (bill.link_state === 'suggested') return { text: 'Is this its payment?', warn: true };
		if (bill.link_state === 'linked' && bill.txn) return { text: `Paid ${dayLabel(bill.txn.booked_on)}`, warn: false };
		return { text: 'No payment yet', warn: true };
	});
</script>

<button class="bill" onclick={onopen}>
	<span class="thumb" class:reading={bill.state === 'reading'}>
		<img src={photoUrl(bill.id)} alt="" loading="lazy" />
	</span>
	<span class="main">
		<span class="name">{bill.merchant ?? (bill.state === 'reading' ? 'New bill' : 'Shop not read')}</span>
		<span class="small" class:warn={status.warn} class:muted={!status.warn}>
			{status.text}{bill.bill_on ? ` · ${dayLabel(bill.bill_on)}` : ''}
		</span>
	</span>
	<span class="amount num">{bill.total_minor !== null ? inr(bill.total_minor) : ''}</span>
</button>

<style>
	.bill {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		width: 100%;
		min-height: 64px;
		padding: var(--s-2) 0;
		background: none;
		border-radius: 0;
		text-align: left;
		justify-content: flex-start;
	}
	.bill:active {
		background: var(--press);
	}
	.thumb {
		flex: none;
		width: 44px;
		height: 56px;
		border-radius: 8px;
		overflow: hidden;
		background: var(--surface);
		border: 1px solid var(--line);
	}
	.thumb img {
		width: 100%;
		height: 100%;
		object-fit: cover;
	}
	.thumb.reading img {
		opacity: 0.45;
	}
	@media (prefers-reduced-motion: no-preference) {
		.thumb.reading {
			animation: breathe 1.6s ease-in-out infinite;
		}
	}
	@keyframes breathe {
		50% {
			border-color: var(--accent-ink);
		}
	}
	.main {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 2px;
	}
	.name {
		font-weight: 650;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.warn {
		color: var(--warn);
	}
	.amount {
		font-weight: 700;
	}
</style>
