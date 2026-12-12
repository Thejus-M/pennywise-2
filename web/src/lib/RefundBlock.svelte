<!-- A payment's refunds and copies (build step 6). Money back for a purchase
     is not income; a copy of a bank line is hidden, never deleted. -->
<script lang="ts">
	import { dayLabel } from './dates.ts';
	import { inr } from './money.ts';

	type Line = {
		id: string;
		state: 'linked' | 'suggested' | 'pending';
		certainty: number;
		txn_id: string | null;
		booked_on: string | null;
		amount_minor: number | null;
		text: string | null;
	};
	export type Refunds = {
		refund_of: Line | null;
		refunds: Line[];
		refunded_minor: number;
		refunded: 'none' | 'partial' | 'full';
		copies: string[];
	};

	let {
		r,
		txnId,
		amount,
		isTransfer,
		busy,
		act
	}: {
		r: Refunds;
		txnId: string;
		amount: number;
		isTransfer: boolean;
		busy: boolean;
		act: (name: string, args: unknown, done: string) => void;
	} = $props();

	const pending = $derived(r.refunds.find((l) => l.state === 'pending'));
	const got = $derived(r.refunds.filter((l) => l.state !== 'pending'));
</script>

{#snippet other(l: Line, label: string)}
	<div class="other">
		<span class="muted small">{label}</span>
		<span class="spread">
			<span class="text">{l.text}</span>
			<span class="amount num">{inr(l.amount_minor ?? 0, { sign: true })}</span>
		</span>
		{#if l.booked_on}<span class="muted small">{dayLabel(l.booked_on)}</span>{/if}
	</div>
{/snippet}

{#snippet dots(n: number)}
	<span class="dots" title="How sure Pennywise is" aria-label="{n} of 3">
		{#each [1, 2, 3] as i (i)}<i class:on={i <= n}></i>{/each}
	</span>
{/snippet}

{#if r.copies.length}
	<section class="box warn">
		<strong>This looks like a copy</strong>
		<span class="muted small">
			Another payment in this account has the same amount and text within 2 days, and the bank showed the same
			balance after both. A real second payment changes the balance.
		</span>
		<div class="row">
			<button class="primary" disabled={busy} onclick={() => act('txn.hide_duplicate', { id: txnId }, 'Copy hidden')}>
				Hide this copy
			</button>
			<button disabled={busy} onclick={() => act('txn.not_duplicate', { id: txnId }, 'Kept both')}>Not a copy</button>
		</div>
	</section>
{/if}

{#if r.refund_of}
	{@const l = r.refund_of}
	<section class="box" class:warn={l.state === 'suggested'}>
		{#if l.state === 'suggested'}
			<strong>Looks like a refund {@render dots(l.certainty)}</strong>
			<span class="muted small">Money back is not income. It takes back part of what the purchase cost.</span>
			{@render other(l, 'For this purchase')}
			<div class="row">
				<button class="primary" disabled={busy} onclick={() => act('refund.confirm', { id: l.id }, 'Marked as a refund')}>
					Yes, a refund
				</button>
				<button disabled={busy} onclick={() => act('refund.reject', { id: l.id }, 'Not a refund')}>No</button>
			</div>
		{:else}
			<strong>Refund</strong>
			<span class="muted small">Not income. It counts against the purchase's category.</span>
			{@render other(l, 'For this purchase')}
			<button class="link" disabled={busy} onclick={() => act('refund.reject', { id: l.id }, 'Not a refund')}>
				Not a refund
			</button>
		{/if}
	</section>
{/if}

{#if amount < 0 && !isTransfer}
	{#if got.length || pending}
		<section class="box" class:warn={!!pending || got.some((l) => l.state === 'suggested')}>
			{#if r.refunded === 'full'}
				<strong>Refunded in full</strong>
			{:else if r.refunded === 'partial'}
				<strong>Refunded {inr(r.refunded_minor)} of {inr(-amount)}</strong>
			{:else if pending}
				<strong>Waiting for a refund</strong>
			{:else}
				<strong>A refund may have come</strong>
			{/if}
			{#each got as l (l.id)}
				{@render other(l, l.state === 'suggested' ? 'Maybe its refund' : 'Refund')}
				{#if l.state === 'suggested'}
					<div class="row">
						<button class="primary" disabled={busy} onclick={() => act('refund.confirm', { id: l.id }, 'Marked as a refund')}>
							Yes, its refund
						</button>
						<button disabled={busy} onclick={() => act('refund.reject', { id: l.id }, 'Not a refund')}>No</button>
					</div>
				{/if}
			{/each}
			{#if pending}
				<button class="link" disabled={busy} onclick={() => act('refund.reject', { id: pending.id }, 'Not waiting any more')}>
					Stop waiting for a refund
				</button>
			{/if}
		</section>
	{/if}
	{#if !pending && r.refunded !== 'full' && !got.some((l) => l.state === 'suggested')}
		<div class="row mark">
			<span class="muted small">Money coming back?</span>
			<button class="chip" disabled={busy} onclick={() => act('refund.expect', { purchase_txn_id: txnId }, 'Waiting for a refund')}>
				Expect a refund
			</button>
		</div>
	{/if}
{/if}

<style>
	.box {
		display: grid;
		gap: var(--s-2);
		padding: var(--s-3);
		border-radius: var(--radius);
		background: var(--surface);
	}
	.box.warn {
		background: var(--warn-bg);
	}
	.other {
		display: grid;
		gap: 2px;
		padding: var(--s-2) 0;
		border-top: 1px solid var(--line);
	}
	.other .text {
		min-width: 0;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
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
