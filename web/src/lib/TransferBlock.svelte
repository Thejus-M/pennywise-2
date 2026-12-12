<!-- A payment's transfer (build step 5): money that only moves between your
     own accounts, pays a card bill or tops up UPI Lite is not spending. -->
<script lang="ts">
	import { dayLabel } from './dates.ts';
	import { accountName } from './ledger.svelte.ts';
	import { inr } from './money.ts';

	export type Transfer = {
		id: string;
		kind: 'own' | 'fee_only' | 'upi_lite' | 'card_bill';
		state: 'linked' | 'suggested';
		certainty: number;
		fee_minor: number | null;
		is_out: boolean;
		other: { txn_id: string; account_id: string; booked_on: string; amount_minor: number; text: string } | null;
	};

	let {
		t,
		txnId,
		amount,
		busy,
		act
	}: {
		t: Transfer | null;
		txnId: string;
		amount: number;
		busy: boolean;
		act: (name: string, args: unknown, done: string) => void;
	} = $props();

	const KIND_NAMES: Record<Transfer['kind'], string> = {
		own: 'Between my accounts',
		fee_only: 'Between my accounts, with a fee',
		upi_lite: 'UPI Lite top-up',
		card_bill: 'Credit card bill'
	};

	// A pair can be own / with a fee / card bill; money out alone can be UPI Lite or a card bill.
	const kinds = $derived(
		(t?.other ? ['own', 'fee_only', 'card_bill'] : ['upi_lite', 'card_bill']) as Transfer['kind'][]
	);
</script>

{#if t}
	<section class="xfer" class:suggested={t.state === 'suggested'}>
		<div class="head">
			<span class="badge" aria-hidden="true">
				<svg viewBox="0 0 24 24"><path d="M4 8h14l-4-4M20 16H6l4 4" /></svg>
			</span>
			<span class="what">
				{#if t.state === 'suggested'}
					<strong>Looks like a transfer</strong>
					<span class="dots" title="How sure Pennywise is" aria-label="{t.certainty} of 3">
						{#each [1, 2, 3] as n (n)}<i class:on={n <= t.certainty}></i>{/each}
					</span>
				{:else}
					<strong>{KIND_NAMES[t.kind]}</strong>
				{/if}
				<span class="muted small">
					{t.fee_minor && t.state === 'linked'
						? `Not spending, not income. Only the ${inr(t.fee_minor)} fee counts as spending.`
						: 'Not spending, not income.'}
				</span>
			</span>
		</div>

		{#if t.other}
			<div class="other">
				<span class="muted small">{t.is_out ? 'Arrived in' : 'Came from'}</span>
				<span class="spread">
					<span>{accountName(t.other.account_id)} · {dayLabel(t.other.booked_on)}</span>
					<span class="amount num">{inr(t.other.amount_minor, { sign: true })}</span>
				</span>
				<span class="muted small text">{t.other.text}</span>
			</div>
		{/if}

		{#if t.state === 'suggested'}
			<div class="row">
				<button class="primary" disabled={busy} onclick={() => act('transfer.confirm', { id: t.id }, 'Marked as a transfer')}>
					Yes, a transfer
				</button>
				<button disabled={busy} onclick={() => act('transfer.reject', { id: t.id }, 'Counted as a payment')}>
					No
				</button>
			</div>
		{:else}
			<div class="seg kinds" role="group" aria-label="Kind of transfer">
				{#each kinds as k (k)}
					<button
						aria-pressed={t.kind === k}
						disabled={busy}
						onclick={() => t.kind !== k && act('transfer.set_kind', { id: t.id, kind: k }, 'Transfer changed')}
					>
						{KIND_NAMES[k].replace('Between my accounts, with a fee', 'With a fee').replace('Between my accounts', 'My accounts')}
					</button>
				{/each}
			</div>
			<button class="link" disabled={busy} onclick={() => act('transfer.reject', { id: t.id }, 'Counted as a payment')}>
				Not a transfer
			</button>
		{/if}
	</section>
{:else if amount < 0}
	<div class="row mark">
		<span class="muted small">Not spending?</span>
		<button class="chip" disabled={busy} onclick={() => act('transfer.link', { out_txn_id: txnId, kind: 'card_bill' }, 'Marked as a card bill')}>
			Card bill
		</button>
		<button class="chip" disabled={busy} onclick={() => act('transfer.link', { out_txn_id: txnId, kind: 'upi_lite' }, 'Marked as UPI Lite')}>
			UPI Lite
		</button>
	</div>
{/if}

<style>
	.xfer {
		display: grid;
		gap: var(--s-3);
		padding: var(--s-3);
		border-radius: var(--radius);
		background: var(--surface);
	}
	.xfer.suggested {
		background: var(--warn-bg);
	}
	.head {
		display: flex;
		gap: var(--s-3);
		align-items: flex-start;
	}
	.badge {
		flex: none;
		display: grid;
		place-items: center;
		width: 36px;
		height: 36px;
		border-radius: 50%;
		background: var(--raised);
		color: var(--accent-ink);
	}
	.badge svg {
		width: 20px;
		height: 20px;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.what {
		display: grid;
		gap: 2px;
	}
	.dots {
		display: inline-flex;
		gap: 3px;
		margin-left: var(--s-2);
		vertical-align: middle;
	}
	.dots i {
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--line);
	}
	.dots i.on {
		background: var(--warn);
	}
	.other {
		display: grid;
		gap: 2px;
		padding-left: calc(36px + var(--s-3));
	}
	.other .text {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.kinds {
		background: var(--bg);
	}
	.kinds button {
		font-size: var(--t-xs);
		padding: 0 var(--s-2);
	}
	.link {
		justify-self: start;
		background: none;
		padding: 0;
		min-height: 40px;
		color: var(--accent-ink);
	}
	.mark {
		align-items: center;
		gap: var(--s-2);
	}
	.chip {
		min-height: 40px;
		padding: 0 var(--s-3);
		background: var(--surface);
		font-size: var(--t-sm);
	}
</style>
