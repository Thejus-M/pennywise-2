<script lang="ts">
	// Petrol paid by card: the card takes 1% more and gives it back later as a line of its own. That line lives
	// here, in the payment: what the petrol cost in the end, or what should still come back.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { rupees as rs } from '#lib/format.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import Menu from '#lib/ui/Menu.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import { dueOf } from './vehicles.ts';

	let { t }: { t: any } = $props();
	const back = $derived<any[]>(t.fuelBack ? store.transactions.filter((x: any) => x.fuelReturn && x.refundOf === t.id) : []);
	const due = $derived(dueOf(t, store.receiptsByTxn[t.id] ?? [], store.today));
</script>

{#if back.length}
	<div class="fb">
		<Icon name="fuel" size={18} />
		<p><b class="num">Petrol cost {rs(-t.amount - t.fuelBack)}</b><span>Paid {rs(-t.amount)}. {rs(t.fuelBack)} came back on {M.formatDate(back[0].date)}.</span></p>
		<Menu label="More about the return" items={[{ icon: 'unlink', label: 'The return is not for this payment', disabled: store.offline, run: () => void store.unlinkRefund(back[0].id) }]} />
	</div>
{:else if due}
	<div class="fb">
		<Icon name="fuel" size={18} />
		<p><b class="num">{rs(due.amount)} {due.late ? 'did not come back' : 'should come back'}</b><span>The card took 1% more than the pump's bill.{due.late ? ' More than 40 days passed.' : ''}</span></p>
	</div>
{/if}

<style>
	.fb { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 4px; color: var(--dim-1); }
	p { flex: 1; min-width: 0; margin: 0; display: grid; gap: 1px; }
	b { color: var(--fg); font-size: 14.5px; }
	span { color: var(--dim-2); font-size: 13px; line-height: 1.4; }
</style>
