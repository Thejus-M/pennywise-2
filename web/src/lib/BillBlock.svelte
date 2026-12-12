<!-- A payment's bills (build step 15), in the payment sheet: the bills linked
     or suggested for it, and "Add a bill photo". -->
<script lang="ts">
	import { message } from './api.ts';
	import BillThumb from './BillThumb.svelte';
	import BillViewer from './BillViewer.svelte';
	import { addBill, type Bill } from './bills.ts';
	import { buzz } from './haptics.ts';
	import { toast } from './ledger.svelte.ts';

	let { bills, txnId, more = false }: { bills: Bill[]; txnId: string; more?: boolean } = $props();

	let open = $state<string | null>(null);
	let sending = $state(false);
	let error = $state('');
	const shown = $derived(bills.find((b) => b.id === open) ?? null);

	async function chosen(e: Event) {
		const input = e.currentTarget as HTMLInputElement;
		const file = input.files?.[0];
		input.value = '';
		if (!file) return;
		sending = true;
		error = '';
		try {
			await addBill(file, txnId);
			buzz('select');
			toast('Bill added. Reading it now.');
		} catch (err) {
			buzz('warn');
			error = message(err);
		} finally {
			sending = false;
		}
	}
</script>

{#if bills.length}
	<section class="bills">
		<strong>{bills.length === 1 ? 'Bill' : `${bills.length} bills`}</strong>
		{#each bills as b (b.id)}<BillThumb bill={b} onopen={() => ((open = b.id), buzz('tap'))} />{/each}
	</section>
{/if}
<label class="add" class:busy={sending}>
	<input type="file" accept="image/*" capture="environment" onchange={chosen} disabled={sending} />
	<svg class="i" viewBox="0 0 24 24" aria-hidden="true"
		><path d="M4 8h3l2-3h6l2 3h3v11H4z" /><circle cx="12" cy="13" r="3.5" /></svg
	>
	{sending ? 'Sending the photo…' : bills.length || more ? 'Add another bill photo' : 'Add a bill photo'}
</label>
{#if error}<div class="error" role="alert">{error}</div>{/if}

{#if shown}<BillViewer bill={shown} onclose={() => (open = null)} />{/if}

<style>
	.bills {
		display: grid;
		gap: var(--s-1);
	}
	.add {
		display: inline-flex;
		align-items: center;
		gap: var(--s-2);
		justify-self: start;
		min-height: 44px;
		padding: 0 var(--s-3);
		border-radius: 999px;
		background: var(--surface);
		font-size: var(--t-sm);
		cursor: pointer;
	}
	.add:active {
		transform: scale(0.97);
	}
	.add.busy {
		opacity: 0.6;
	}
	.add input {
		position: absolute;
		width: 1px;
		height: 1px;
		opacity: 0;
	}
	.add:focus-within {
		outline: 2px solid var(--accent);
	}
</style>
