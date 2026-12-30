<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	// The local model's answer for one payment: the category, why, and a yes or a
	// no. A payment with a category of its own keeps it until the yes.
	import { store } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';

	let { t, inRow = false }: { t: any; inRow?: boolean } = $props();
	const cat = $derived(t.ai.subcategory ? `${t.ai.category} › ${t.ai.subcategory}` : t.ai.category);
	const own = (e: Event) => e.stopPropagation();
	import CatIcon from '#lib/ui/CatIcon.svelte';
	import { hasIcon } from '#lib/p2/catIcons.ts';
	const n = $derived(t.ai.suggest);
	const nName = $derived(n ? (n.parent ? `${n.category} › ${n.subcategory}` : n.category) : '');
	let adding = $state(false);
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="ai" class:inrow={inRow} onclick={own}>
	<div class="what">
		<span class="cat"><Icon name="sparkle" size={15} /><b>{!t.ai.category ? 'No listed category fits' : t.ai.change ? `Change to ${cat}?` : cat}</b></span>
		<span class="why">{t.ai.reason || 'The AI gave no reason.'}</span>
	</div>
	{#if n}<div class="new">
		<span class="ni">{#if hasIcon(n.icon)}<CatIcon glyph={n.icon} size={15} />{:else}<Icon name="plus" size={15} />{/if}</span>
		<span class="nt">Better: a new {n.parent ? 'subcategory' : 'category'} <b>{nName}</b></span>
		<Button small kind="quiet" disabled={adding} onclick={async () => { adding = true; await store.newAiCategory(t); adding = false; }}>Add and use</Button>
	</div>{/if}
	<div class="acts">
		{#if t.ai.category}<Button kind="tonal" onclick={() => void store.approveAi([t.id])}><Icon name="check" size={15} /> Approve</Button>{/if}
		<Button title={t.ai.change ? 'Keep the category it has' : 'Take this category away'} onclick={() => void store.rejectAi(t.id)}>Reject</Button>
	</div>
</div>

<style>
	.ai { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; padding: 10px 10px 10px 13px; border-radius: var(--r-md); background: var(--accent-container); color: var(--fg); }
	.what { flex: 1 1 200px; min-width: 0; display: grid; gap: 2px; }
	.cat { display: inline-flex; align-items: center; gap: 7px; min-width: 0; color: var(--accent-text); font-size: 14px; }
	.cat :global(svg) { flex: none; }
	.cat b { min-width: 0; font-weight: 700; overflow-wrap: anywhere; }
	.why { font-size: 14px; line-height: 1.4; overflow-wrap: anywhere; }
	.new { flex: 1 1 100%; order: 3; display: flex; align-items: center; gap: 8px; padding-top: 6px; border-top: 1px solid color-mix(in srgb, var(--accent-text) 18%, transparent); font-size: 13px; }
	.new .ni { flex: none; display: grid; place-items: center; width: 24px; height: 24px; border-radius: 50%; background: color-mix(in srgb, var(--accent-text) 14%, transparent); color: var(--accent-text); }
	.new .nt { flex: 1; min-width: 0; overflow-wrap: anywhere; }
	.acts { flex: none; display: flex; gap: 6px; margin-left: auto; }
	@media (pointer: coarse) { }
	/* Under its row in the list: lined up with the name. */
	.inrow { margin: 0 12px 8px 60px; }
	@media (max-width: 899px) { .inrow { margin-left: 12px; } }
</style>
