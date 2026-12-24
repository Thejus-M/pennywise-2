<script lang="ts">
	// The day a card's bill closes and the day it is due, set by hand: some banks' pages
	// do not show them. A later fetch that reads them replaces these.
	import { store } from '#lib/store.svelte.ts';

	let { card, label }: { card: any; label: string } = $props();
	let dialog = $state<HTMLDialogElement>();
	let closes = $state('');
	let due = $state('');
	const id = $props.id();
	const ok = (s: string) => s === '' || (/^\d{1,2}$/.test(s) && +s >= 1 && +s <= 31);
	const valid = $derived(ok(closes) && ok(due) && !(due && !closes));

	function open() {
		closes = String(card.billingDay ?? '');
		due = String(card.p2?.dueDay ?? '');
		dialog?.showModal();
	}
	function save(e: SubmitEvent) {
		e.preventDefault();
		if (!valid) return;
		store.write(['card-days', card.accountId, closes || '-', due || '-']);
		dialog?.close();
	}
</script>

<button class="open" disabled={store.offline} onclick={open} aria-label="{label} bill days of {card.bank} ••{card.last4}">{label}</button>
<dialog bind:this={dialog} aria-labelledby="{id}-t" onclick={(e) => e.target === dialog && dialog?.close()}>
	<form onsubmit={save}>
		<h2 id="{id}-t">Bill days of {card.bank} ••{card.last4}</h2>
		<label><span>Bill closes on day</span><input inputmode="numeric" maxlength="2" placeholder="1–31" bind:value={closes} /></label>
		<label><span>Pay by day</span><input inputmode="numeric" maxlength="2" placeholder="1–31" bind:value={due} /></label>
		<p>Both are on the paper or email bill. A month with fewer days uses its last day.</p>
		{#if !valid}<p class="debit" role="alert">{due && !closes ? 'Enter the closing day too.' : 'A day is from 1 to 31.'}</p>{/if}
		<div class="acts">
			<button type="button" class="b" onclick={() => dialog?.close()}>Cancel</button>
			<button class="b go" disabled={!valid}>Save</button>
		</div>
	</form>
</dialog>

<style>
	.open { min-height: 32px; padding: 0; background: none; border: 0; font: inherit; font-weight: 700; color: var(--accent-text); }
	.open:hover { text-decoration: underline; text-underline-offset: 3px; }
	.open:disabled { opacity: 0.5; }
	dialog { width: min(360px, calc(100vw - 32px)); padding: 20px; border: 1px solid var(--hairline); border-radius: var(--r-lg); background: var(--surface); color: var(--fg); text-align: left; white-space: normal; }
	dialog::backdrop { background: rgb(0 0 0 / 0.5); }
	form { display: grid; gap: 14px; }
	h2 { margin: 0; font-size: 16px; font-weight: 700; }
	label { display: flex; align-items: center; justify-content: space-between; gap: 12px; font-size: 14px; }
	input { width: 84px; height: 44px; padding: 0 12px; border-radius: var(--r-md); border: 1px solid var(--border-normal); background: var(--raised); color: var(--fg); font-size: 16px; text-align: right; }
	p { margin: 0; font-size: 13px; line-height: 1.45; color: var(--dim-1); }
	p.debit { color: var(--debit); }
	.acts { display: flex; justify-content: flex-end; gap: 8px; }
	.b { min-height: 44px; padding: 0 16px; border-radius: var(--r-md); background: var(--chip); color: var(--fg); font-size: 14px; font-weight: 700; }
	.go { background: var(--accent); color: var(--on-accent); }
	.go:disabled { opacity: 0.5; }
	@media (max-width: 899px) { .open { min-height: 44px; } }
</style>
