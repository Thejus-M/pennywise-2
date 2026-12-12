<!-- The khata page: payments grouped by day, each day closed with its total
     (DESIGN.md §6). Swipe a row left to mark it reviewed. -->
<script lang="ts">
	import AccountTag from './AccountTag.svelte';
	import { run } from './ledger.svelte.ts';
	import { dayLabel } from './dates.ts';
	import { longPress, swipe } from './gestures.ts';
	import { buzz } from './haptics.ts';
	import { categoryLabel, ledger, type TxnRow } from './ledger.svelte.ts';
	import { inr } from './money.ts';
	import CatRing from './CatRing.svelte';

	let {
		rows,
		showDays = true,
		selected = null,
		onselect
	}: {
		rows: TxnRow[];
		showDays?: boolean;
		/** Selection mode: the selected ids (null: not selecting). */
		selected?: Set<string> | null;
		/** Toggle one row; a long press on a row starts selection with it. */
		onselect?: (id: string) => void;
	} = $props();

	// Only spending and money in count in a day's total; moves between your own
	// accounts and loans do not (DATA-MODEL flows).
	const COUNTED = new Set(['income', 'expense', 'refund', 'reimbursement']);

	const days = $derived.by(() => {
		const out: { day: string; rows: TxnRow[]; total: number }[] = [];
		for (const r of rows) {
			const last = out[out.length - 1];
			if (last && (!showDays || last.day === r.booked_on)) last.rows.push(r);
			else out.push({ day: r.booked_on, rows: [r], total: 0 });
		}
		for (const d of out) d.total = d.rows.reduce((s, r) => s + (r.flow && COUNTED.has(r.flow) ? r.amount_minor : 0), 0);
		return out;
	});

	function account(id: string) {
		return ledger.accounts.find((a) => a.id === id);
	}

	const RAIL: Record<string, string> = { upi: 'U', upi_lite: 'U', upi_credit: 'U', neft: 'NEFT', imps: 'IMPS', rtgs: 'RTGS', nach: 'NACH', atm: 'ATM' };
	const KIND: Record<string, string> = { card_bill: 'card bill', own: 'self', upi_lite: 'UPI Lite', fee_only: 'fee' };

	function sub(r: TxnRow): { text: string; warn: boolean } {
		if (r.dup) return { text: 'A copy?', warn: true };
		if (r.refund === 'suggested') return { text: 'Refund?', warn: true };
		if (r.refund === 'pending') return { text: 'Waiting for a refund', warn: true };
		if (r.transfer?.state === 'suggested') return { text: 'Transfer?', warn: true };
		if (r.refund === 'linked') return { text: `Refund · ${categoryLabel(r.category_id) || 'no category'}`, warn: false };
		if (r.split_lines > 0 && r.my_category_id) return { text: categoryLabel(r.my_category_id), warn: false };
		if (r.split_lines > 0) return { text: `Split into ${r.split_lines}`, warn: false };
		if (r.flow === null) return { text: 'Not counted yet', warn: true };
		if (!r.category_id) return { text: 'Needs a category', warn: true };
		return { text: categoryLabel(r.category_id), warn: false };
	}


	async function reviewed(r: TxnRow) {
		if (!r.to_review) return;
		buzz('select');
		try {
			await run('txn.review', { id: r.id, reviewed: true }, 'Marked as reviewed');
		} catch {
			buzz('warn');
		}
	}

	function open(r: TxnRow) {
		if (selected) onselect?.(r.id);
		else ledger.openTxn = r.id;
	}
</script>

{#each days as d (d.day + d.rows[0].id)}
	<section class="day">
		{#if showDays}
			<h3>
				<span>{dayLabel(d.day)}</span>
				{#if d.total !== 0}<span class="num">{inr(d.total, { short: true, sign: true })}</span>{/if}
			</h3>
		{/if}
		<ul>
			{#each d.rows as r (r.id)}
				{@const s = sub(r)}
				<li use:swipe={{ left: () => !selected && reviewed(r) }} class:picked={selected?.has(r.id)} class:open={ledger.openTxn === r.id}>
					<button
						class="row-btn"
						onclick={() => open(r)}
						use:longPress={() => onselect && (buzz('select'), onselect(r.id))}
						aria-pressed={selected ? selected.has(r.id) : undefined}
					>
						{#if selected}
							<span class="tick" class:on={selected.has(r.id)} aria-hidden="true">
								{#if selected.has(r.id)}<svg class="i" viewBox="0 0 24 24"><path d="M5 12.5l4.5 4.5L19 7.5" /></svg>{/if}
							</span>
						{:else}
							<span class="ringwrap">
								<CatRing id={r.category_id ?? r.my_category_id} />
								{#if r.bills}<span class="billmark" title="{r.bills} bill{r.bills === 1 ? '' : 's'}" aria-label="{r.bills} bill{r.bills === 1 ? '' : 's'}"><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 3h12v18l-3-2-3 2-3-2-3 2z" /><path d="M9 8h6M9 12h6" /></svg>{#if r.bills > 1}<b>{r.bills}</b>{/if}</span>{/if}
							</span>
						{/if}
						<span class="main">
							<span class="title">
								{#if r.transfer?.state === 'linked' && r.transfer.peer_account_id}
									{@const out = r.amount_minor < 0}
									<span class="text move">
										<AccountTag id={out ? r.account_id : r.transfer.peer_account_id} />
										<svg class="i arrow" viewBox="0 0 24 24" aria-label="to"><path d="M5 12h13M13 6l6 6-6 6" /></svg>
										<AccountTag id={out ? r.transfer.peer_account_id : r.account_id} />
									</span>
								{:else}
									<span class="text">{r.name ?? r.text}</span>
								{/if}
								{#if r.recurring}<svg class="i rec" viewBox="0 0 24 24" role="img" aria-label="Recurring"><path d="M17 2l4 4-4 4" /><path d="M3 11v-1a4 4 0 0 1 4-4h14" /><path d="M7 22l-4-4 4-4" /><path d="M21 13v1a4 4 0 0 1-4 4H3" /></svg>{/if}
								{#if r.locked}<span class="muted" title="Checked and locked" aria-label="Locked">🔒</span>{/if}
								{#if r.to_review}<span class="dot" title="Needs a look"></span>{/if}
							</span>
							<span class="meta">
								{#if r.transfer?.state === 'linked' && r.transfer.peer_account_id}
									<span>{KIND[r.transfer.kind] ?? 'transfer'}</span>
									<span class="dots" title="How sure Pennywise is" aria-label="{r.transfer.certainty} of 3">
										{#each [1, 2, 3] as n (n)}<i class:on={n <= r.transfer.certainty}></i>{/each}
									</span>
								{:else}
									<span class="where">
										{#if RAIL[r.rail]}<span class="rail" class:u={r.rail.startsWith('upi')} title={r.rail}>{RAIL[r.rail]}</span>{/if}
										<AccountTag id={r.account_id} pill={false} />
									</span>
									{#if r.people.length}
										<span class="people" title={r.people.join(', ')}>
											<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="9" cy="8" r="3.5" /><path d="M2.5 20a6.5 6.5 0 0 1 13 0" /><path d="M16 4.5a3.5 3.5 0 0 1 0 7M18.5 20a6.5 6.5 0 0 0-3-5.5" /></svg>
											{r.people.join(', ').toUpperCase()}
										</span>
									{/if}
								{/if}
								{#if !(r.transfer?.state === 'linked' && r.transfer.peer_account_id)}{#if s.warn}<span class="cat warn">{s.text}</span>{:else}<span class="cat">{s.text}</span>{/if}{/if}
								{#if !showDays}<span class="day">{dayLabel(r.booked_on)}</span>{/if}
							</span>
							{#if r.note || r.remark}<span class="remark">{r.note || r.remark}</span>{/if}
						</span>
						<span class="amount" class:in={r.amount_minor > 0} class:out={r.amount_minor < 0 && r.flow !== 'transfer'}
							>{inr(r.amount_minor, { short: true, sign: true })}</span
						>
					</button>
				</li>
			{/each}
		</ul>
	</section>
{/each}

<style>
	/* Wide lists: account, people and category line up in columns. */
	section {
		container-type: inline-size;
	}
	@container (min-width: 820px) {
		.meta {
			display: grid !important;
			grid-template-columns: 210px 190px minmax(0, 1fr) auto;
			align-items: center;
		}
		.meta .where {
			grid-column: 1;
		}
		.meta .people {
			grid-column: 2;
			min-width: 0;
			overflow: hidden;
			text-overflow: ellipsis;
		}
		.meta .cat {
			grid-column: 3;
		}
		.meta .day {
			grid-column: 4;
		}
	}
	/* While a payment is open, the others step back (Pennywise 1). */
	:global(main.docked:has(li.open)) li:not(.open) {
		opacity: 0.72;
	}
	li {
		transition: opacity var(--t-fast) var(--ease-out);
	}
	li.open {
		background: rgb(var(--accent-rgb) / 0.1);
		box-shadow: inset 3px 0 0 var(--accent);
	}
	.rail {
		flex: none;
		display: inline-grid;
		place-items: center;
		min-width: 16px;
		height: 16px;
		padding: 0 3px;
		border-radius: 4px;
		font-size: 0.68em;
		font-weight: 700;
		color: var(--muted);
		background: color-mix(in srgb, var(--fg) 10%, transparent);
	}
	.rail.u {
		color: #fff;
		background: #5f259f;
	}
	.where {
		display: inline-flex;
		align-items: center;
		gap: 5px;
		min-width: 0;
	}
	.people {
		display: inline-flex;
		align-items: center;
		gap: 4px;
		min-width: 0;
		color: var(--warn);
		font-weight: 700;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.people .i,
	.rec {
		flex: none;
		width: 14px;
		height: 14px;
	}
	.rec {
		color: var(--warn);
	}
	.move {
		display: inline-flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
		font-size: 0.92em;
	}
	.arrow {
		flex: none;
		width: 14px;
		height: 14px;
		opacity: 0.7;
	}
	.dots {
		display: inline-flex;
		gap: 3px;
		align-items: center;
	}
	.dots i {
		width: 5px;
		height: 5px;
		border-radius: 50%;
		background: color-mix(in srgb, var(--fg) 22%, transparent);
	}
	.dots i.on {
		background: var(--warn);
	}
	.remark {
		display: block;
		font-size: 0.8em;
		color: var(--muted);
		font-style: italic;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.day {
		position: relative;
		/* Long lists: the browser skips laying out days that are off screen. */
		content-visibility: auto;
		contain-intrinsic-size: auto 400px;
	}
	.picked {
		background: var(--surface);
	}
	.tick {
		flex: none;
		display: grid;
		place-items: center;
		width: 40px;
		height: 40px;
		border-radius: 50%;
		border: 2px solid var(--muted);
	}
	.tick.on {
		background: var(--accent);
		border-color: var(--accent);
		color: var(--on-accent);
	}
	/* The red ledger margin (DESIGN.md §4). */
	.day ul::before {
		content: '';
		position: absolute;
		top: 0;
		bottom: 0;
		left: calc(var(--margin-x) - var(--side));
		width: 1px;
		background: var(--margin);
		pointer-events: none;
	}
	h3 {
		position: sticky;
		top: 0;
		z-index: 2;
		display: flex;
		justify-content: space-between;
		align-items: baseline;
		gap: var(--s-3);
		margin: 0;
		padding: var(--s-4) 0 var(--s-1);
		background: var(--bg);
		font-size: var(--t-sm);
		font-weight: 650;
		color: var(--muted);
		letter-spacing: 0;
	}
	h3 .num {
		color: var(--fg);
		font-weight: 700;
	}
	ul {
		position: relative;
		list-style: none;
		margin: 0;
		padding: 0;
	}
	li {
		touch-action: pan-y;
	}
	.row-btn {
		display: flex;
		width: calc(100% + 2 * var(--side));
		margin: 0 calc(-1 * var(--side));
		align-items: center;
		gap: var(--s-4);
		text-align: left;
		background: none;
		padding: 7px var(--side);
		min-height: 58px;
		font-weight: 400;
	}
	.main {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 1px;
		padding-left: 4px;
	}
	.title {
		display: flex;
		align-items: center;
		gap: 6px;
		min-width: 0;
	}
	.text {
		font-size: 16px;
		font-weight: 650;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.ringwrap {
		position: relative;
		flex: none;
		display: inline-flex;
	}
	/* The widget's bill mark: a small receipt on the ring's corner. */
	.billmark {
		position: absolute;
		right: -4px;
		bottom: -4px;
		display: inline-flex;
		align-items: center;
		gap: 1px;
		height: 18px;
		min-width: 18px;
		padding: 0 3px;
		border-radius: 9px;
		background: var(--bg);
		border: 1.5px solid var(--warn);
		color: var(--warn);
		font-size: 10px;
		line-height: 1;
	}
	.billmark svg {
		width: 11px;
		height: 11px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
	}
	.dot {
		flex: none;
		width: 7px;
		height: 7px;
		border-radius: 50%;
		background: var(--warn);
	}
	.meta {
		display: flex;
		gap: 6px;
		font-size: var(--t-sm);
		color: var(--muted);
		min-width: 0;
		white-space: nowrap;
	}
	.meta > span {
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.meta {
		align-items: center;
	}
	.meta .where {
		flex: none;
		max-width: 62%;
		display: inline-flex;
	}
	.meta .day {
		flex: none;
	}
	.warn {
		color: var(--warn);
		font-weight: 600;
	}
	.amount {
		font-size: 16px;
		padding-left: var(--s-1);
	}
</style>
