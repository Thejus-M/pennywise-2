<script lang="ts">
	import { holdConfirm } from '#lib/motion.ts';
	// Money moved between your own accounts: one row for both legs, not
	// counted as spending or income. FEATURES §11.
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import UpiMark from '#lib/ui/UpiMark.svelte';
	import MatchDots from '#lib/ui/MatchDots.svelte';
	import AccountMark from '#lib/ui/AccountMark.svelte';
	import CardChoice from './CardChoice.svelte';

	let { x }: { x: any } = $props();
	/** A paid card bill stays a card bill when the card itself is not fetched. */
	const cardBill = $derived(!!x.oneSided && !!x.real?.transferCard);
	/** The user said that the card is not in the app: nothing more comes. */
	const away = $derived(cardBill && !!x.real?.transferAway);
	/** Money to UPI Lite: the balance is on the phone, in an app. No account ever comes for it. */
	const lite = $derived(!!x.oneSided && !!x.real?.transferLite);
	const kind = $derived(cardBill ? 'card' : M.transferKind(x));
	const meta = $derived(M.transferMeta(kind) ?? { tag: '', pips: 0, tone: 'accent', certainty: '' });
	/** A side on a credit card makes it a card bill: one dot for the bank, one for the card. */
	const ofCard = $derived(cardBill || [x.out, x.in].some((l: any) => l && !l.ghost && l.accountType === 'credit'));
	const lit = $derived(ofCard ? [!!x.out && !x.out.ghost, !!x.in && !x.in.ghost] : [1, 2, 3].map((n) => n <= meta.pips));
	const certainty = $derived(lite ? '' : !ofCard ? meta.certainty : lit[0] && lit[1] ? 'both sides are here' : lit[0] ? (away ? 'the card is not in the app' : 'the card is not fetched yet') : 'the bank is not fetched yet');
	const open = $derived(store.openId === x.id);
	let choosing = $state(false);
	const amount = $derived(Math.abs(x.out?.amount ?? x.in?.amount ?? 0));
	const fee = $derived(x.out?.transferFee ?? 0);
	const pill = (t: any) => (t.ghost ? (lite ? 'UPI Lite' : cardBill ? (t.bank ? `${t.bank} ${x.real.transferTo ? '••' + x.real.transferTo : 'card'}` : 'Credit card') : t.bank || 'Other bank') : t.accountType === 'credit' ? `${t.bank} ••${t.last4}` : M.accountChipText(t, store.cardOverviews, store.accountNames));
	/** The card on a side: also the one that a bill was paid to and that is not fetched. */
	const cardOf = (t: any) => (t?.ghost ? (cardBill && t.bank ? { bank: t.bank, last4: x.real.transferTo } : null) : t?.accountType === 'credit' ? { bank: t.bank, last4: t.last4 } : null);
	const legs = $derived([x.out, x.in].filter((l: any) => l && !l.ghost));
	const missing = $derived((x.out?.ghost ? x.out : x.in)?.bank);
	/** How the two sides were matched, in the widget's few words. */
	const tag = $derived(lite ? 'top-up' : kind === 'missing' && missing ? `${missing} missing` : ({ ref: 'same ref', card: 'card bill', self: 'own name', user: 'by you', missing: 'one side', lone: 'one side' } as Record<string, string>)[kind] ?? '');
	const icon = $derived(lite ? 'link' : kind === 'card' ? 'card' : kind === 'self' ? 'swap' : kind === 'missing' ? 'question' : 'link');
	/** Room is short on a phone: whole rupees without ".00". */
	const short = (n: number) => '₹' + M.formatGrouped(n).replace(/\.00$/, '');
</script>

{#snippet side(t: any)}
	{@const c = cardOf(t)}
	<span class="leg" class:ghost={t?.ghost && !lite}>
		<span class="acc">{#if c}
			{@const network = M.cardNetwork({ accountType: 'credit', last4: c.last4 }, store.cardOverviews)}
			<span class="chip few"><AccountMark card tight {...c} {network} size={13} /></span><span class="chip full"><AccountMark card {...c} {network} size={13} /></span>
		{:else}{#if lite && t?.ghost}<UpiMark size={15} />{:else}<BankMark bank={t?.bank} size={14} />{/if}<span class="chip">{#if t?.ghost || !t?.last4}{pill(t)}{:else}<span class="few">••{t.last4}</span><span class="full">{pill(t)}</span>{/if}</span>{/if}</span>
		<span class="left">{t?.ghost ? (lite ? 'on the phone' : away ? 'not in the app' : 'not fetched') : t?.accountType === 'credit' ? '' : t?.balance != null ? short(t.balance) : ''}</span>
	</span>
{/snippet}

<div class="wrap">
	<div
		class="row"
		class:current={open}
		data-row
		data-id={x.id}
		role="button"
		tabindex="0"
		aria-expanded={open}
		aria-label="Transfer of {short(amount)}, {pill(x.out)} to {pill(x.in)}. {tag}"
		onclick={() => (store.openId = open ? null : x.id)}
		onkeydown={(e) => {
			if (e.key === 'Enter' || e.key === 'ArrowRight') store.openId = x.id;
			else if (e.key === 'ArrowLeft' || e.key === 'Escape') store.openId = null;
			else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
				const rows = [...document.querySelectorAll<HTMLElement>('[data-row]')];
				const next = rows[rows.indexOf(e.currentTarget as HTMLElement) + (e.key === 'ArrowDown' ? 1 : -1)];
				next?.focus();
				if (store.wide && next?.dataset.id) store.openId = next.dataset.id;
			} else return;
			e.preventDefault();
		}}
	>
		<span class="avatar" aria-hidden="true"><Icon name={icon} size={20} /></span>
		<span class="flow">{@render side(x.out)}<span class="arrow" aria-label="to"><Icon name="arrow" size={16} /></span>{@render side(x.in)}</span>
		<span class="end">
			<span class="amt">{short(amount)}</span>
			<span class="how" class:amber={meta.tone === 'amber' && !lite} title={certainty ? `Match: ${certainty}` : ''}>
				{#if fee > 0}<span title="Bank charge, counted as spending">+{short(fee)} fee</span>{/if}
				{tag}{#if meta.pips && !lite}<MatchDots {lit} word={certainty} />{/if}
				{#if x.isNew || store.isNew(x.out) || store.isNew(x.in)}<b title="A fetch added it in the last 30 minutes">New</b>{/if}
			</span>
		</span>
	</div>
	{#if open}
		<div class="details">
			<div class="both">
				{#each legs as l (l.id)}
					<div>
						<p><b>{l.amount < 0 ? 'Out of' : 'Into'} {pill(l)}</b></p>
						<p>{M.formatFullDate(l.date)}{#if l.balance != null}<span class="dim">{' · '}balance after <span class="num">₹{M.formatGrouped(l.balance)}</span></span>{/if}</p>
						<p class="raw">{l.merchant}</p>
					</div>
				{/each}
			</div>
			<p class="dim">Not counted as spending or income{certainty ? ` · match: ${certainty}` : ''}.</p>
			{#if fee > 0}<p class="dim">The bank charged <span class="num">₹{M.formatGrouped(fee)}</span> on this transfer. That part counts as spending, under Bank &amp; Card Fees.</p>{/if}
			{#if cardBill}
				{#if choosing}<CardChoice id={x.real.id} onclose={() => (choosing = false)} />
				{:else}<p class="dim">{away ? 'You said: a card that is not in the app.' : x.real.transferTo ? 'The card side comes with the next fetch of this card.' : 'Which card did it pay?'}</p>{/if}
			{/if}
			<div class="acts">
				{#if x.oneSided && !cardBill && !lite && x.real?.amount < 0 && x.real.p2?.transferLink}<button class="link" onclick={() => store.liteTransfer(x.real.p2.transferLink)}>It went to UPI Lite</button>{/if}
				{#if cardBill && !choosing}<button class="link" onclick={() => (choosing = true)}>{x.real.transferTo || away ? 'Another card' : 'Choose the card'}</button>{/if}
				{#if x.real?.p2?.transferLink || !x.oneSided}<button class="link" use:holdConfirm={{ onConfirm: () => store.splitTransfer(legs.map((l: any) => l.id)) }}>Hold: {cardBill ? 'not a card bill' : 'not a transfer'}</button>{/if}
			</div>
		</div>
	{/if}
</div>

<style>
	/* The widget's card: the accent colour says that this money only moved. */
	.wrap { container-type: inline-size; }
	.row { display: flex; align-items: center; gap: 10px; min-height: 56px; margin: 2px 0; padding: 5px 8px; border: 1px solid rgb(var(--accent-rgb) / 0.4); border-radius: var(--r-lg); background: rgb(var(--accent-rgb) / 0.08); cursor: pointer; outline-offset: -2px; transition: background-color 120ms var(--ease); }
	@media (hover: hover) { .row:hover { background: rgb(var(--accent-rgb) / 0.13); } }
	.row:active, .row.current { background: rgb(var(--accent-rgb) / 0.18); }
	.avatar { flex: none; width: 36px; height: 36px; border-radius: 50%; background: rgb(var(--accent-rgb) / 0.26); color: var(--accent-text); display: grid; place-items: center; }
	.flow { flex: 1; min-width: 0; display: flex; align-items: flex-start; gap: 8px; }
	.leg { min-width: 0; display: grid; gap: 2px; }
	.acc { display: flex; align-items: center; gap: 5px; min-height: 22px; white-space: nowrap; }
	.chip { padding: 1px 6px; border-radius: var(--r-sm); background: rgb(var(--fg-rgb) / 0.1); font-size: 13px; font-weight: 600; }
	.left { min-height: 16px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-family: var(--mono); font-size: 12px; color: var(--dim-2); }
	.ghost .chip, .ghost .left { font-style: italic; color: var(--pending); }
	.arrow { flex: none; display: grid; place-items: center; height: 22px; color: var(--accent-text); }
	.end { flex: none; display: grid; justify-items: end; gap: 2px; }
	.amt { font-family: var(--mono); font-size: 15px; font-weight: 700; }
	.how { display: inline-flex; align-items: center; gap: 5px; font-size: 12px; font-weight: 600; color: var(--accent-text); white-space: nowrap; }
	.how.amber { color: var(--pending); }
	@container (max-width: 359px) { .flow { gap: 5px; } .acc { gap: 3px; } .chip { padding-inline: 4px; font-size: 12px; } .left { font-size: 11px; } }
	.full { display: none; }
	.both { display: grid; gap: 10px; }
	.acts { display: flex; flex-wrap: wrap; gap: 4px 18px; }
	/* A laptop has the width: one line, the names in full, and an arrow from one side to the other. */
	@container (min-width: 640px) {
		.row { min-height: 47px; margin: 0; padding: 3px 9px; }
		.avatar { width: 32px; height: 32px; }
		.flow { align-items: center; gap: 14px; }
		.leg { flex: 0 1 auto; display: flex; align-items: center; gap: 10px; }
		.few { display: none; }
		.full { display: inline; }
		.end { display: flex; align-items: center; gap: 16px; margin-left: 14px; }
		.how { order: -1; }
		.amt { font-size: 14px; min-width: 96px; text-align: right; }
		.both { grid-template-columns: 1fr 1fr; gap: 24px; }
	}
	@container (min-width: 640px) and (max-width: 799px) { .left { display: none; } }
	.details {
		padding: 4px 12px 12px 64px;
		font-size: 13px;
		animation: open 200ms var(--ease);
	}
	.details p {
		margin: 3px 0;
		overflow-wrap: anywhere;
	}
	.both > div { min-width: 0; }
	.raw,
	.dim {
		color: var(--dim-2);
	}
	.link {
		margin-top: 6px;
		color: var(--accent-text);
		font-weight: 700;
		min-height: 36px;
	}
	@media (max-width: 639px) {
		.details {
			padding-left: 12px;
		}
	}
	@keyframes open {
		from {
			opacity: 0;
			transform: translateY(-4px);
		}
	}
</style>
