<script lang="ts">
	import { rupees as money } from '#lib/format.ts';
	// The "Paid" screen of a UPI app. The remark is the point of it: a note for
	// the payment, or the one thing that was bought.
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
	const u = $derived(receipt.upi ?? {});
	const save = (set: Record<string, unknown>, what: string) => store.editBill(receipt.id, [{ op: 'block', block: 'upi', set }], `${what} saved.`);
	const head = (field: 'merchant' | 'date', what: string) => (value: string | number | null) => store.editBill(receipt.id, [{ op: 'head', field, value }], `${what} saved.`);
	const field = (name: string, what: string) => (value: string | number | null) => save({ [name]: value }, what);
	/** The bank's own text holds the same number: this is certainly the payment. */
	const same = $derived(!!u.ref && !!txn && [txn.merchant, txn.refNo, txn.raw].some((x) => String(x ?? '').includes(u.ref)));
	const failed = $derived(/^(fail|declin)/i.test(u.status ?? ''));
	let badRef = $state(false);
	function saveRef(v: string | number | null) {
		const d = String(v ?? '').replace(/\D/g, '');
		badRef = !!v && d.length !== 12;
		if (!badRef) save({ ref: d || null }, 'UPI number');
	}
</script>

<article class="slip" aria-label="UPI payment to {receipt.merchant || 'someone'}">
	<header>
		{#if show(receipt.merchant)}<p class="to">Paid to</p>
		<h3><InlineEdit value={receipt.merchant} label="Paid to" {editable} empty="Add who was paid" align="center" onsave={head('merchant', 'Name')} /></h3>{/if}
		{#if show(u.vpa)}<p class="vpa"><InlineEdit value={u.vpa} label="UPI ID" {editable} empty="Add the UPI ID" allowEmpty align="center" onsave={field('vpa', 'UPI ID')} /></p>{/if}
		{#if show(receipt.total)}<p class="amt"><InlineEdit value={receipt.total} text={receipt.total != null ? money(receipt.total) : ''} kind="number" label="Amount" {editable} empty="Add the amount" align="center" onsave={(v) => save({ amount: v == null ? null : Math.round(Number(v) * 100) }, 'Amount')} /></p>{/if}
		{#if failed}<p class="state bad"><Icon name="warning" size={15} /> The app says this payment failed</p>{/if}
	</header>

	{#if show(u.remark)}
		<div class="remark">
			<p class="words"><Icon name={u.remark_is === 'item' ? 'tag' : 'note'} size={16} /><InlineEdit value={u.remark} label="Remark" {editable} empty="Add the remark" allowEmpty onsave={(v) => save({ remark: v, ...(u.remark_is ? {} : { remark_is: 'note' }) }, 'Remark')} /></p>
			{#if u.remark && editable}
				<div class="is" role="group" aria-label="The remark is">
					<button type="button" aria-pressed={u.remark_is !== 'item'} onclick={() => u.remark_is === 'item' && save({ remark_is: 'note' }, 'Note')}>A note</button>
					<button type="button" aria-pressed={u.remark_is === 'item'} onclick={() => u.remark_is !== 'item' && save({ remark_is: 'item' }, 'Item')}>What I bought</button>
				</div>
			{/if}
		</div>
	{/if}

	<dl>
		<Fact label="Date" value={receipt.date} text={receipt.date ? M.formatDate(receipt.date) : ''} kind="date" {editable} onsave={head('date', 'Date')} />
		<Fact label="Time" value={u.time} text={u.time ? M.formatClock(u.time) : ''} kind="time" {editable} onsave={field('time', 'Time')} />
		<Fact label="UPI transaction ID" value={u.ref} text={spaced(u.ref)} mono {editable} onsave={saveRef} />
		<Fact label="App" value={u.app} {editable} onsave={field('app', 'App')} />
	</dl>
	{#if !txn && receipt.assignWhole?.people?.length}<p class="state"><Icon name="users" size={15} /> <a href="/split/photo/{receipt.id}">Split with {receipt.assignWhole.people.join(', ')}</a>. It counts when the payment comes.</p>{/if}
	{#if badRef}<p class="state bad" role="alert"><Icon name="warning" size={15} /> A UPI transaction ID has 12 digits</p>
	{:else if same}<p class="state good"><Icon name="checkcircle" size={15} /> The bank has the same ID</p>{/if}
</article>

<style>
	.slip { container-type: inline-size; min-width: 0; display: grid; gap: 16px; padding: 22px 18px 18px; border-radius: var(--r-lg); background: var(--surface); box-shadow: inset 0 0 0 1px var(--hairline); }
	header { display: grid; justify-items: center; gap: 2px; text-align: center; }
	header > * { margin: 0; max-width: 100%; }
	.to { font-size: 13px; color: var(--dim-2); }
	h3 { font-size: 18px; font-weight: 750; overflow-wrap: anywhere; }
	.vpa { font-size: 13px; color: var(--dim-2); overflow-wrap: anywhere; }
	.amt { margin-top: 8px; font-size: 34px; line-height: 1.15; font-weight: 750; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
	.remark { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 14px; padding: 10px 12px; border-radius: var(--r-md); background: var(--sunken); }
	.words { flex: 1 1 10em; min-width: 0; margin: 0; display: flex; align-items: center; gap: 9px; font-size: 15px; font-weight: 600; overflow-wrap: anywhere; }
	.words :global(svg) { flex: none; color: var(--dim-2); }
	.is { display: flex; gap: 3px; padding: 3px; border-radius: var(--r-md); background: var(--raised); }
	.is button { min-height: 32px; padding: 0 11px; border-radius: var(--r-sm); font-size: 13px; font-weight: 650; color: var(--dim-1); }
	.is button[aria-pressed='true'] { background: var(--fill-selected); color: var(--fg); }
	dl { margin: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px 18px; }
	@container (min-width: 520px) { dl { grid-template-columns: auto auto minmax(0, 1fr) auto; } }
	.state { margin: 0; display: flex; align-items: center; gap: 7px; font-size: 13px; font-weight: 600; }
	.good { color: var(--credit); }
	.bad { color: var(--debit); }
	@media (pointer: coarse) { .is button { min-height: 44px; } }
</style>
