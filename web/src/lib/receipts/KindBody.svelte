<script lang="ts">
	// The text of a bill photo, drawn as what it is: a shop's paper, a payment
	// slip, a salary slip, a ticket or a dashboard. Same props for each.
	import { setEmpties } from './empties.ts';
	import BillPaper from './BillPaper.svelte';
	import MovieTicket from './kinds/MovieTicket.svelte';
	import PetrolDash from './kinds/PetrolDash.svelte';
	import SalarySlip from './kinds/SalarySlip.svelte';
	import TrainTicket from './kinds/TrainTicket.svelte';
	import UpiSlip from './kinds/UpiSlip.svelte';
	import WhichDate from './WhichDate.svelte';
	import { kindOf } from './kinds.ts';

	let {
		receipt,
		txn = null,
		editable = false,
		arrange = false,
		compact = false,
		active = $bindable(null),
		onsplit,
		ontoggle,
		toggleLabel
	}: {
		receipt: any;
		txn?: any;
		editable?: boolean;
		arrange?: boolean;
		compact?: boolean;
		active?: string | null;
		onsplit?: () => void;
		ontoggle?: () => void;
		toggleLabel?: string;
	} = $props();
	setEmpties(() => arrange);
	const kind = $derived(kindOf(receipt).id);
</script>

<WhichDate {receipt} />
{#if kind === 'upi'}<UpiSlip {receipt} {txn} {editable} />
{:else if kind === 'salary'}<SalarySlip {receipt} {editable} {arrange} />
{:else if kind === 'train'}<TrainTicket {receipt} {txn} {editable} />
{:else if kind === 'petrol'}<PetrolDash {receipt} {txn} {editable} />
{:else if kind === 'movie'}<MovieTicket {receipt} {txn} {editable} {arrange} {compact} bind:active {onsplit} />
{:else}<BillPaper {receipt} {txn} {editable} {arrange} {compact} bind:active {onsplit} {ontoggle} {toggleLabel} />{/if}
