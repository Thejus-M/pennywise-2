<script lang="ts">
	import { rupees as money } from '#lib/format.ts';
	// A train ticket: from and to first, joined by the line they travel on.
	// Under the tear line, what it cost.
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import InlineEdit from '#lib/ui/InlineEdit.svelte';
	import { empties } from '#lib/receipts/empties.ts';
	import Fact from './Fact.svelte';
	import { spaced } from '../kinds.ts';

	let { receipt, txn = null, editable = false }: { receipt: any; txn?: any; editable?: boolean } = $props();
	const blank = empties();
	/** Has this value, or it can be added now. */
	const show = (v: unknown) => (v !== null && v !== undefined && v !== '') || (editable && blank());
	const t = $derived(receipt.ticket ?? {});
	const save = (name: string, what: string) => (v: string | number | null) => store.editBill(receipt.id, [{ op: 'block', block: 'ticket', set: { [name]: v } }], `${what} saved.`);
	const count = (n: number | null | undefined, one: string, many: string) => (n ? `${n} ${n === 1 ? one : many}` : '');
	const people = $derived([count(t.adults, 'adult', 'adults'), count(t.children, 'child', 'children')].filter(Boolean).join(', '));
	const same = $derived(txn && receipt.total != null && Math.abs(Math.abs(txn.amount) - receipt.total) < 0.005);
</script>

<article class="ticket" aria-label="Train ticket{t.from && t.to ? `, ${t.from} to ${t.to}` : ''}">
	<div class="stub">
		{#if show(t.from || t.to)}<div class="way">
			{#if show(t.from)}<div class="stop"><small>From</small><b><InlineEdit value={t.from} label="From" {editable} empty="Add" onsave={save('from', 'Station')} /></b></div>{/if}
			<div class="line" aria-hidden="true"><i></i><Icon name="train" size={20} /><i></i></div>
			{#if show(t.to)}<div class="stop to"><small>To</small><b><InlineEdit value={t.to} label="To" {editable} empty="Add" align="right" onsave={save('to', 'Station')} /></b></div>{/if}
		</div>{/if}
		{#if t.via || t.km}<p class="via">{[t.via ? 'via ' + t.via : '', t.km ? t.km + ' km' : ''].filter(Boolean).join(', ')}</p>{/if}
		<dl>
			<Fact label="Travel date" value={t.date} text={t.date ? M.formatDate(t.date) : ''} kind="date" {editable} onsave={save('date', 'Travel date')} />
			<Fact label="Leaves" value={t.time} text={t.time ? M.formatClock(t.time) : ''} kind="time" {editable} onsave={save('time', 'Time')} />
			<Fact label="Class" value={t.class} {editable} onsave={save('class', 'Class')} />
			<Fact label="Train" value={t.train_name} text={[t.train_no, t.train_name].filter(Boolean).join(' ')} {editable} onsave={save('train_name', 'Train')} />
			{#if t.coach || t.seats}<Fact label="Coach and seat" value={t.seats} text={[t.coach, t.seats].filter(Boolean).join(', ')} {editable} onsave={save('seats', 'Seat')} />{/if}
			{#if people}<Fact label="Travellers" value={people} onsave={() => {}} />{/if}
			{#if t.uts_no && !t.pnr}<Fact label="UTS number" value={t.uts_no} mono {editable} onsave={save('uts_no', 'UTS number')} />
			{:else}<Fact label="PNR" value={t.pnr} text={spaced(t.pnr)} mono {editable} onsave={save('pnr', 'PNR')} />{/if}
			<Fact label="Booked on" value={t.booked_on} text={t.booked_on ? M.formatDate(t.booked_on) : ''} kind="date" {editable} onsave={save('booked_on', 'Booking date')} />
		</dl>
	</div>
	<div class="tear" aria-hidden="true"></div>
	<div class="cost">
		{#if show(receipt.total)}<span>Fare</span>
		<b><InlineEdit value={receipt.total} text={receipt.total != null ? money(receipt.total) : ''} kind="number" label="Fare" {editable} empty="Add the fare" align="right" onsave={(v) => store.editBill(receipt.id, [{ op: 'block', block: 'ticket', set: { fare: v == null ? null : Math.round(Number(v) * 100) } }], 'Fare saved.')} /></b>{/if}
		{#if same}<p><Icon name="checkcircle" size={15} /> This is what you paid</p>{/if}
	</div>
</article>

<style>
	.ticket { --notch: 9px; container-type: inline-size; min-width: 0; filter: drop-shadow(0 0 0.5px rgb(var(--fg-rgb) / 0.55)); }
	/* Two pieces of card; the bites of the tear line are cut out of both. */
	.stub { display: grid; gap: 14px; padding: 20px 20px 16px; border-radius: var(--r-lg) var(--r-lg) 0 0; background: radial-gradient(circle var(--notch) at 0 100%, transparent 97%, var(--surface)) left / 51% 100% no-repeat, radial-gradient(circle var(--notch) at 100% 100%, transparent 97%, var(--surface)) right / 51% 100% no-repeat; }
	.cost { display: grid; grid-template-columns: 1fr auto; align-items: baseline; gap: 4px 16px; padding: 16px 20px 18px; border-radius: 0 0 var(--r-lg) var(--r-lg); background: radial-gradient(circle var(--notch) at 0 0, transparent 97%, var(--surface)) left / 51% 100% no-repeat, radial-gradient(circle var(--notch) at 100% 0, transparent 97%, var(--surface)) right / 51% 100% no-repeat; font-weight: 700; }
	.tear { height: 0; margin: 0 16px; border-top: 2px dashed rgb(var(--fg-rgb) / 0.24); position: relative; z-index: 1; margin-bottom: -2px; }
	.way { display: grid; grid-template-columns: minmax(0, auto) minmax(56px, 1fr) minmax(0, auto); align-items: end; gap: 12px; }
	.stop { display: grid; gap: 1px; min-width: 0; }
	.stop small { font-size: 12px; color: var(--dim-2); }
	.stop b { font-size: 22px; line-height: 1.2; font-weight: 750; letter-spacing: -0.015em; overflow-wrap: anywhere; }
	.to { text-align: right; justify-items: end; }
	.line { display: flex; align-items: center; gap: 8px; padding-bottom: 4px; color: var(--accent-text); }
	.line i { flex: 1; height: 2px; border-radius: 1px; background: currentColor; opacity: 0.45; }
	.via { margin: -8px 0 0; font-size: 13px; color: var(--dim-2); text-align: center; }
	dl { margin: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px 18px; }
	@container (min-width: 480px) { dl { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
	@container (max-width: 380px) { .stop b { font-size: 18px; } .way { gap: 8px; } }
	.cost b { font-size: 24px; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
	.cost p { grid-column: 1 / -1; margin: 0; display: flex; align-items: center; gap: 7px; font-size: 13px; font-weight: 600; color: var(--credit); }
</style>
