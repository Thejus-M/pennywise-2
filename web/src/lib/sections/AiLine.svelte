<script lang="ts">
	// The local model's answer for one payment: the category, why, and a yes or a
	// no. A payment with a category of its own keeps it until the yes.
	import { store } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';

	let { t, inRow = false }: { t: any; inRow?: boolean } = $props();
	const cat = $derived(t.ai.subcategory ? `${t.ai.category} › ${t.ai.subcategory}` : t.ai.category);
	const own = (e: Event) => e.stopPropagation();
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="ai" class:inrow={inRow} onclick={own}>
	<div class="what">
		<span class="cat"><Icon name="sparkle" size={15} /><b>{t.ai.change ? `Change to ${cat}?` : cat}</b></span>
		<span class="why">{t.ai.reason || 'The AI gave no reason.'}</span>
	</div>
	<div class="acts">
		<button type="button" class="btn yes" onclick={() => void store.approveAi([t.id])}><Icon name="check" size={15} /> Approve</button>
		<button type="button" class="btn" title={t.ai.change ? 'Keep the category it has' : 'Take this category away'} onclick={() => void store.rejectAi(t.id)}>Reject</button>
	</div>
</div>

<style>
	.ai { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; padding: 10px 10px 10px 13px; border-radius: var(--r-md); background: var(--accent-container); color: var(--fg); }
	.what { flex: 1 1 200px; min-width: 0; display: grid; gap: 2px; }
	.cat { display: inline-flex; align-items: center; gap: 7px; min-width: 0; color: var(--accent-text); font-size: 14px; }
	.cat :global(svg) { flex: none; }
	.cat b { min-width: 0; font-weight: 700; overflow-wrap: anywhere; }
	.why { font-size: 13.5px; line-height: 1.4; overflow-wrap: anywhere; }
	.acts { flex: none; display: flex; gap: 6px; margin-left: auto; }
	.btn { display: inline-flex; align-items: center; gap: 6px; min-height: 36px; padding: 0 13px; border-radius: var(--r-md); background: var(--chip); color: var(--fg); font-size: 13.5px; font-weight: 700; white-space: nowrap; }
	.btn:hover { background: var(--chip-hover); }
	.btn.yes { background: var(--credit-container); color: var(--credit); }
	@media (pointer: coarse) { .btn { min-height: 44px; } }
	/* Under its row in the list: lined up with the name. */
	.inrow { margin: 0 12px 8px 60px; }
	@media (max-width: 899px) { .inrow { margin-left: 12px; } }
</style>
