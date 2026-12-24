<script lang="ts">
	import { holdConfirm } from '#lib/motion.ts';
	// Money moved between your own accounts: one row for both legs, not
	// counted as spending or income. FEATURES §11.
	import { store, M } from '#lib/store.svelte.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import NetworkMark from '#lib/ui/NetworkMark.svelte';

	let { x }: { x: any } = $props();
	const meta = $derived(M.transferMeta(M.transferKind(x)) ?? { tag: '', pips: 0, tone: 'accent', certainty: '' });
	const open = $derived(store.openId === x.id);
	const amount = $derived(Math.abs(x.out?.amount ?? x.in?.amount ?? 0));
	const fee = $derived(x.out?.transferFee ?? 0);
	const pill = (t: any) => (t.ghost ? (t.bank || 'Other bank') : M.accountChipText(t, store.cardOverviews, store.accountNames));
	const legs = $derived([x.out, x.in].filter((l: any) => l && !l.ghost));
	const tagText = (t: string) => t.charAt(0) + t.slice(1).toLowerCase();
</script>

{#snippet net(t: any)}
	{@const network = t && !t.ghost ? M.cardNetwork(t, store.cardOverviews) : ''}
	{#if network}<NetworkMark {network} size={10} />{/if}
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
		<span class="avatar" aria-hidden="true">
			<svg viewBox="0 0 24 24"><path d="M7 7h12l-3-3M17 17H5l3 3" /></svg>
		</span>
		<span class="body">
			<span class="r">
				<span class="name">
					Transfer
					{#if x.isNew}<span class="tag new">new</span>{/if}
				</span>
				<span class="amt">₹{M.formatGrouped(amount)}</span>
			</span>
			<span class="r meta">
				<span class="route">
					<span class="leg" class:ghost={x.out?.ghost}>{@render net(x.out)}<BankMark bank={x.out?.bank} size={10} />{pill(x.out)}</span>
					<span class="arrow">→</span>
					<span class="leg" class:ghost={x.in?.ghost}>{@render net(x.in)}<BankMark bank={x.in?.bank} size={10} />{pill(x.in)}</span>
				</span>
				{#if fee > 0}<span class="tag" title="Bank charge, counted as spending">+<span class="num">₹{M.formatGrouped(fee)}</span> fee</span>{/if}
				{#if meta.tag}<span class="tag" class:amber={meta.tone === 'amber'} title={meta.certainty}>{x.oneSided && (x.out?.ghost ? x.out : x.in)?.bank ? `${(x.out?.ghost ? x.out : x.in).bank} missing` : tagText(meta.tag)}</span>{/if}
			</span>
		</span>
	</div>
	{#if open}
		<div class="details">
			{#each legs as l (l.id)}
				<p>
					<b>{l.amount < 0 ? 'Out' : 'In'}</b>
					{M.formatFullDate(l.date)} · {pill(l)} · <span class="num">{M.formatAmount(l)}</span>
					{#if l.balance != null}<span class="dim">{' · '}balance after <span class="num">₹{M.formatGrouped(l.balance)}</span></span>{/if}
				</p>
				<p class="raw">{l.merchant}</p>
			{/each}
			<p class="dim">Not counted as spending or income{meta.certainty ? ` · match: ${meta.certainty}` : ''}.</p>
			{#if fee > 0}<p class="dim">The bank charged <span class="num">₹{M.formatGrouped(fee)}</span> on this transfer. That part counts as spending, under Bank &amp; Card Fees.</p>{/if}
			{#if !x.oneSided}
				<button class="link" use:holdConfirm={{ onConfirm: () => store.splitTransfer(legs.map((l: any) => l.id)) }}>Hold: not a transfer</button>
			{/if}
		</div>
	{/if}
</div>

<style>
	.row {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 60px;
		padding: 8px 12px;
		border-radius: var(--r-lg);
		cursor: pointer;
		outline-offset: -2px;
		transition: background-color 120ms var(--ease);
	}
	@media (hover: hover) {
		.row:hover {
			background: var(--fill-hover);
		}
	}
	.row.current {
		background: var(--row-selected);
	}
	.avatar {
		flex: none;
		width: 40px;
		height: 40px;
		border-radius: 50%;
		background: var(--chip);
		color: var(--dim-1);
		display: grid;
		place-items: center;
	}
	.avatar svg {
		width: 20px;
		height: 20px;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.9;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.body {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 3px;
	}
	.r {
		display: flex;
		align-items: center;
		gap: 10px;
		min-width: 0;
	}
	.r > :first-child {
		flex: 1;
		min-width: 0;
	}
	.name {
		display: flex;
		align-items: center;
		gap: 8px;
		font-size: 15px;
		font-weight: 600;
	}
	.amt {
		flex: none;
		font-family: var(--mono);
		font-size: 15px;
		font-weight: 700;
		color: var(--dim-1);
	}
	.meta {
		flex-wrap: wrap;
		font-size: 13px;
		color: var(--dim-2);
	}
	.meta > .route {
		flex: 0 0 auto; /* never squeezed: the tag wraps below instead */
	}
	.route {
		display: flex;
		align-items: center;
		gap: 6px;
		white-space: nowrap;
	}
	.leg {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		flex: none;
	}
	.leg.ghost {
		flex: none;
		padding-right: 3px; /* italic overhang */
		font-style: italic;
		color: var(--pending);
	}
	.arrow {
		opacity: 0.7;
	}
	.tag {
		flex: none;
		font-size: 11px;
		font-weight: 700;
		padding: 1px 8px;
		border-radius: var(--r-sm);
		background: var(--chip);
		color: var(--dim-1);
	}
	.tag.amber {
		background: color-mix(in srgb, var(--pending) 18%, transparent);
		color: var(--pending);
	}
	.tag.new {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.details {
		padding: 4px 12px 12px 64px;
		font-size: 13px;
		animation: open 200ms var(--ease);
	}
	.details p {
		margin: 3px 0;
		overflow-wrap: anywhere;
	}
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
