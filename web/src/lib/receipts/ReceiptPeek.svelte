<script lang="ts">
	// A quick look at a bill without opening it: the photo next to the text bill.
	import { store } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import KindBody from './KindBody.svelte';

	let { receipt, txn, onopen }: { receipt: any; txn: any; onopen: () => void } = $props();
	const hasPhoto = $derived(!!(receipt.thumbPath || receipt.storedPath));
</script>

<div class="peek" class:nophoto={!hasPhoto}>
	{#if hasPhoto}
		<button type="button" class="photo" aria-label="Open the bill with its photo" onclick={onopen}><img src={store.photoUrl(receipt.id)} alt="The bill" loading="lazy" /></button>
	{/if}
	<div class="text">
		<KindBody {receipt} {txn} compact />
		<button type="button" class="open" onclick={onopen}><Icon name="expand" size={16} /> Open and edit</button>
	</div>
</div>

<style>
	.peek { display: grid; grid-template-columns: minmax(180px, 300px) minmax(0, 560px); gap: 16px; align-items: start; padding: 8px 12px 18px 50px; }
	.peek.nophoto { grid-template-columns: minmax(0, 560px); }
	.photo { display: block; max-height: 420px; overflow: hidden; border-radius: var(--r-md); background: var(--sunken); cursor: zoom-in; }
	.photo img { display: block; width: 100%; }
	.text { display: grid; gap: 10px; justify-items: start; min-width: 0; }
	.text > :global(article) { width: 100%; }
	.text > :global(.paper) { background: var(--raised); }
	.open { display: inline-flex; align-items: center; gap: 8px; min-height: 36px; padding: 0 14px; border-radius: var(--r-md); background: var(--chip); font-size: 14px; font-weight: 700; }
	@media (hover: hover) { .open:hover { background: var(--chip-hover); } }
	@media (max-width: 899px) {
		.peek, .peek.nophoto { grid-template-columns: minmax(0, 1fr); padding: 4px 0 8px; }
		.photo { max-height: 46vh; }
		.open { min-height: 46px; width: 100%; justify-content: center; }
	}
</style>
