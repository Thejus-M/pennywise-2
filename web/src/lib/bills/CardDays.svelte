<script lang="ts">
	// The day a card's bill closes and the day it is due, set by hand: some banks' pages
	// do not show them. A later fetch that reads them replaces these.
	import { store } from '#lib/store.svelte.ts';
	import Button from '#lib/ui/Button.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';

	let { card, label }: { card: any; label: string } = $props();
	let shown = $state(false);
	let closes = $state('');
	let due = $state('');
	const id = $props.id();
	const ok = (s: string) => s === '' || (/^\d{1,2}$/.test(s) && +s >= 1 && +s <= 31);
	const valid = $derived(ok(closes) && ok(due) && !(due && !closes));

	function open() {
		closes = String(card.billingDay ?? '');
		due = String(card.p2?.dueDay ?? '');
		shown = true;
	}
	function save(e: SubmitEvent) {
		e.preventDefault();
		if (!valid) return;
		store.write(['card-days', card.accountId, closes || '-', due || '-']);
		shown = false;
	}
</script>

<button class="open" disabled={store.offline} onclick={open} aria-label="{label} bill days of {card.bank} ••{card.last4}">{label}</button>
{#if shown}
<Sheet title="Bill days" sub="{card.bank} ••{card.last4}" size={420} onclose={() => (shown = false)}>
	<form id={id} onsubmit={save}>
		<label><span>Bill generation day</span><input inputmode="numeric" maxlength="2" placeholder="1–31" bind:value={closes} /></label>
		<label><span>Payment due day</span><input inputmode="numeric" maxlength="2" placeholder="1–31" bind:value={due} /></label>
		<p>The bill calls them “Statement date” and “Payment due date”. Type only the day of the month. A month with fewer days uses its last day.</p>
		{#if !valid}<p class="debit" role="alert">{due && !closes ? 'Enter the closing day too.' : 'A day is from 1 to 31.'}</p>{/if}
	</form>
	{#snippet foot()}
		<Button onclick={() => (shown = false)}>Cancel</Button>
		<Button kind="main" type="submit" form={id} disabled={!valid}>Save</Button>
	{/snippet}
</Sheet>
{/if}

<style>
	.open { min-height: 32px; padding: 0; background: none; border: 0; font: inherit; font-weight: 700; color: var(--accent-text); }
	@media (hover: hover) { .open:hover { text-decoration: underline; text-underline-offset: 3px; } }
	.open:disabled { opacity: 0.5; }
	form { display: grid; gap: 14px; }
	label { display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: 14px; }
	input { width: 84px; height: 44px; padding: 0 12px; border-radius: var(--r-md); border: 1px solid var(--border-normal); background: var(--raised); color: var(--fg); font-size: 16px; text-align: right; }
	p { margin: 0; font-size: 13px; line-height: 1.45; color: var(--dim-1); }
	p.debit { color: var(--debit); }
	@media (max-width: 899px) { .open { min-height: 44px; } }
</style>
