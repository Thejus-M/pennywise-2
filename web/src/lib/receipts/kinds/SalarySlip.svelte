<script lang="ts">
	import { grouped } from '#lib/format.ts';
	import Button from '#lib/ui/Button.svelte';
	// A salary slip: what was earned, what was taken off, and what reached the
	// bank. The three sums are checked by the server (bill_kind.rs).
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import InlineEdit from '#lib/ui/InlineEdit.svelte';
	import { empties } from '#lib/receipts/empties.ts';
	import { monthName } from '../kinds.ts';

	let { receipt, editable = false, arrange = false }: { receipt: any; editable?: boolean; arrange?: boolean } = $props();
	const blank = empties();
	/** Has this value, or it can be added now. */
	const show = (v: unknown) => (v !== null && v !== undefined && v !== '') || (editable && blank());
	type Side = 'earnings' | 'deductions';
	const s = $derived(receipt.salary ?? {});
	const save = (set: Record<string, unknown>, what: string) => store.editBill(receipt.id, [{ op: 'block', block: 'salary', set }], what);
	const paise = (v: string | number | null) => (v == null || v === '' ? null : Math.round(Number(v) * 100));
	const amt = (p: number) => (p < 0 ? '−' : '') + grouped(p / 100);
	const sum = (rows: any[] | undefined) => (rows ?? []).reduce((a: number, l: any) => a + (l.amount ?? 0), 0);
	const checks = $derived<any[]>(receipt.facts?.checks ?? []);
	const wrong = (what: string) => checks.find((c) => c.what === what && !c.ok);
	const net = $derived(checks.find((c) => c.what === 'net'));
	const off = $derived(s.total_deductions ?? sum(s.deductions));
	const setLine = (side: Side, i: number, part: Record<string, unknown>) => save({ [side]: s[side].map((l: any, k: number) => (k === i ? { ...l, ...part } : l)) }, 'Line saved.');
	const cut = (side: Side, i: number) => save({ [side]: s[side].filter((_: any, k: number) => k !== i) }, `${s[side][i].label} removed.`);

	let adding = $state<Side | ''>('');
	let label = $state('');
	let amount = $state('');
	let error = $state('');
	function add(e: Event) {
		e.preventDefault();
		const n = Number(amount.replace(/[₹,\s]/g, ''));
		if (!label.trim()) return void (error = 'Type a name for the line');
		if (!(n > 0)) return void (error = 'Type the amount as a number');
		const side = adding as Side;
		save({ [side]: [...(s[side] ?? []), { label: label.trim(), amount: Math.round(n * 100) }] }, `${label.trim()} added.`);
		adding = '';
	}
	const focus = (n: HTMLElement) => n.focus();
</script>

{#snippet column(side: Side, title: string, totalKey: 'gross' | 'total_deductions', totalLabel: string)}
	{@const bad = wrong(side)}
	{#if show(s[side]?.length || s[totalKey])}<section aria-label={title}>
		<h4>{title}</h4>
		<ul>
			{#each s[side] ?? [] as l, i (i)}
				<li>
					<InlineEdit value={l.label} label="Name of the line" {editable} onsave={(v) => setLine(side, i, { label: v })} />
					<span class="num v"><InlineEdit value={l.amount / 100} text={amt(l.amount)} kind="number" label="Amount of {l.label}" {editable} align="right" onsave={(v) => setLine(side, i, { amount: paise(v) ?? 0 })} /></span>
					{#if arrange}<button type="button" class="cut" aria-label="Remove {l.label}" title="Remove {l.label}" onclick={() => cut(side, i)}><Icon name="close" size={14} /></button>{/if}
				</li>
			{/each}
		</ul>
		{#if arrange}
			{#if adding === side}
				<form onsubmit={add}>
					<input bind:value={label} use:focus aria-label="Name" placeholder="Name" maxlength="60" />
					<input class="num" bind:value={amount} inputmode="decimal" aria-label="Amount" placeholder="0" />
					<Button type="submit">Add</Button>
					<Button onclick={() => (adding = '')}>Cancel</Button>
					{#if error}<p class="err" role="alert">{error}</p>{/if}
				</form>
			{:else}<button type="button" class="more" onclick={() => { adding = side; label = amount = error = ''; }}><Icon name="plus" size={15} /> Add a line</button>{/if}
		{/if}
		{#if show(s[totalKey])}<p class="total"><span>{totalLabel}</span><span class="num"><InlineEdit value={s[totalKey] != null ? s[totalKey] / 100 : null} text={s[totalKey] != null ? amt(s[totalKey]) : ''} kind="number" label={totalLabel} {editable} empty="Add" allowEmpty align="right" onsave={(v) => save({ [totalKey]: paise(v) }, `${totalLabel} saved.`)} /></span></p>{/if}
		{#if bad}<p class="warn"><Icon name="warning" size={14} /><span>The lines add up to {amt(bad.got_minor)}</span></p>{/if}
	</section>{/if}
{/snippet}

<article class="slip" aria-label="Salary slip{receipt.merchant ? ' of ' + receipt.merchant : ''}">
	<header>
		<div>
			{#if show(receipt.merchant)}<h3><InlineEdit value={receipt.merchant} label="Employer" {editable} empty="Add the employer" onsave={(value) => store.editBill(receipt.id, [{ op: 'head', field: 'merchant', value }], 'Employer saved.')} /></h3>{/if}
			{#if show(s.employee)}<p><InlineEdit value={s.employee} label="Employee" {editable} empty="Add the name" allowEmpty onsave={(v) => save({ employee: v }, 'Name saved.')} /></p>{/if}
		</div>
		<div class="when">
			{#if show(s.month)}<p class="month"><InlineEdit value={s.month} text={monthName(s.month)} label="Month, like 2026-11" {editable} empty="Add the month (2026-11)" onsave={(v) => { if (/^\d{4}-(0[1-9]|1[0-2])$/.test(String(v))) save({ month: v }, 'Month saved.'); else store.toast('Type the month like 2026-11.', 'debit', undefined, 'bill'); }} /></p>{/if}
			{#if s.pay_date || s.days_paid}<p>{[s.pay_date ? 'Paid ' + M.formatDate(s.pay_date) : '', s.days_paid ? `${s.days_paid} days` : ''].filter(Boolean).join(', ')}</p>{/if}
		</div>
	</header>
	<div class="sides">
		{@render column('earnings', 'Earned', 'gross', 'Gross pay')}
		{@render column('deductions', 'Taken off', 'total_deductions', 'Total taken off')}
	</div>
	<footer>
		{#if show(s.net)}<p class="net"><span>Net pay</span><b class="num"><InlineEdit value={s.net != null ? s.net / 100 : null} text={s.net != null ? '₹' + amt(s.net) : ''} kind="number" label="Net pay" {editable} empty="Add the net pay" align="right" onsave={(v) => save({ net: paise(v) }, 'Net pay saved.')} /></b></p>{/if}
		{#if net}
			<p class="check" class:bad={!net.ok}><Icon name={net.ok ? 'checkcircle' : 'warning'} size={15} /><span class="num">{amt(s.gross)} − {amt(off)} = {amt(net.got_minor)}</span>{#if !net.ok}<span>, but the slip says {amt(net.says_minor)}</span>{/if}</p>
		{/if}
	</footer>
</article>

<style>
	.slip { container-type: inline-size; min-width: 0; display: grid; gap: 16px; padding: 18px; border-radius: var(--r-lg); background: var(--surface); box-shadow: inset 0 0 0 1px var(--hairline); font-size: 14px; }
	p, h3, h4 { margin: 0; }
	header { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 4px 20px; }
	header > div { min-width: 0; }
	h3 { font-size: 17px; font-weight: 750; overflow-wrap: anywhere; }
	header p { font-size: 13px; color: var(--dim-1); }
	.month { font-size: 15px; font-weight: 700; color: var(--fg); }
	.sides { display: grid; gap: 20px 28px; }
	@container (min-width: 500px) { .sides { grid-template-columns: repeat(2, minmax(0, 1fr)); } .when { text-align: right; } }
	section { min-width: 0; display: grid; gap: 8px; grid-template-rows: auto 1fr; align-content: start; }
	h4 { padding-bottom: 6px; border-bottom: 1px solid var(--sep); font-size: 13px; font-weight: 700; color: var(--dim-1); }
	ul { margin: 0; padding: 0; list-style: none; display: grid; gap: 6px; align-content: start; }
	li, .total { display: flex; align-items: baseline; justify-content: space-between; gap: 12px; min-width: 0; }
	li > :global(:first-child) { min-width: 0; overflow-wrap: anywhere; }
	li .v { flex: none; margin-left: auto; }
	.total { padding-top: 8px; border-top: 1px solid var(--sep); font-weight: 700; }
	.warn { display: flex; align-items: center; gap: 6px; font-size: 13px; font-weight: 600; color: var(--pending); }
	footer { display: grid; gap: 8px; padding: 14px; border-radius: var(--r-md); background: var(--sunken); }
	.net { display: flex; flex-wrap: wrap; align-items: baseline; justify-content: space-between; gap: 4px 16px; font-weight: 700; }
	.net b { font-size: 28px; line-height: 1.15; letter-spacing: -0.02em; font-family: var(--sans); }
	.net b :global(.num) { font-family: var(--sans); }
	.check { display: flex; flex-wrap: wrap; align-items: center; gap: 2px 7px; font-size: 13px; font-weight: 600; color: var(--credit); }
	.check.bad { color: var(--pending); }
	.cut { flex: none; align-self: center; width: 28px; height: 28px; display: grid; place-items: center; border-radius: var(--r-sm); color: var(--dim-3); }
	@media (hover: hover) { .cut:hover { background: var(--debit-container); color: var(--debit); } }
	.more { justify-self: start; display: inline-flex; align-items: center; gap: 6px; min-height: 36px; font-size: 13.5px; font-weight: 650; color: var(--accent-text); }
	form { display: flex; flex-wrap: wrap; gap: 6px; }
	form input { flex: 2 1 7em; min-width: 0; min-height: 36px; padding: 0 10px; border: 1px solid var(--hairline); border-radius: var(--r-sm); background: var(--raised); color: inherit; font-size: 14px; }
	form input.num { flex: 1 1 5em; text-align: right; }
	.err { flex-basis: 100%; font-size: 13px; color: var(--debit); }
	@media (pointer: coarse) { .cut { width: 40px; height: 40px; } .more, form input { min-height: 44px; } }
</style>
