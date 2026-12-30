<script lang="ts">
	// The local model's answer for one payment: the category with its icon, why, and a yes or a no.
	// A payment with a category of its own keeps it until the yes. With no listed category that fits,
	// the new one the model named is the answer: its icon is the model's, else one found from its name.
	import Button from '#lib/ui/Button.svelte';
	import { store, M } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import CatIcon from '#lib/ui/CatIcon.svelte';
	import { guessIcon, hasIcon } from '#lib/p2/catIcons.ts';

	let { t, inRow = false }: { t: any; inRow?: boolean } = $props();
	const own = (e: Event) => e.stopPropagation();
	const n = $derived(t.ai.suggest);
	const listed = $derived(!!t.ai.category);
	const nName = $derived(n ? (n.parent ? `${n.category} › ${n.subcategory}` : n.category) : '');
	const nGlyph = $derived(n ? (hasIcon(n.icon) ? n.icon : guessIcon(n.parent ? n.subcategory : n.category)) : '');
	const name = $derived(listed ? (t.ai.subcategory ? `${t.ai.category} › ${t.ai.subcategory}` : t.ai.category) : nName);
	const glyph = $derived(listed ? M.subcategoryIcon(t.ai.category, t.ai.subcategory, store.categories) || M.categoryIcon(t.ai.category, store.categories) : nGlyph);
	let adding = $state(false);
	async function add() {
		adding = true;
		await store.newAiCategory(t);
		adding = false;
	}
</script>

<!-- svelte-ignore a11y_no_static_element_interactions, a11y_click_events_have_key_events -->
<div class="ai" class:inrow={inRow} onclick={own}>
	<span class="tag"><Icon name="sparkle" size={12} />{t.ai.change ? 'The AI suggests a change' : listed ? 'The AI suggests' : 'The AI suggests a new category'}</span>
	<div class="main">
		<span class="ico">{#if glyph}<CatIcon {glyph} size={20} />{:else}<Icon name="sparkle" size={18} />{/if}</span>
		<div class="what">
			<b>{name || 'No category fits'}{#if !listed && n}<span class="new-chip">New</span>{/if}</b>
			{#if t.ai.change && t.category}<span class="from">Now: {t.subcategory ? `${t.category} › ${t.subcategory}` : t.category}</span>{/if}
			<span class="why">{t.ai.reason || 'The AI gave no reason.'}</span>
		</div>
	</div>
	{#if listed && n}
		<button type="button" class="better" disabled={adding} onclick={add}>
			<span class="bi"><CatIcon glyph={nGlyph} size={15} /></span>
			<span class="bt">Better: a new {n.parent ? 'subcategory' : 'category'} <b>{nName}</b></span>
			<span class="bgo">Add and use</span>
		</button>
	{/if}
	<div class="acts">
		<Button kind="quiet" title={t.ai.change ? 'Keep the category it has' : 'Take this away'} onclick={() => void store.rejectAi(t.id)}>{t.ai.change ? 'Keep mine' : 'Reject'}</Button>
		{#if listed}<Button kind="main" onclick={() => void store.approveAi([t.id])}><Icon name="check" size={15} /> {t.ai.change ? 'Change it' : 'Approve'}</Button>
		{:else if n}<Button kind="main" busy={adding} onclick={add}><Icon name="plus" size={15} /> Add and use</Button>{/if}
	</div>
</div>

<style>
	.ai { display: grid; gap: 10px; padding: 12px 14px; border-radius: var(--r-lg); background: color-mix(in srgb, var(--accent-container) 70%, var(--surface)); border: 1px solid color-mix(in srgb, var(--accent-text) 16%, transparent); color: var(--fg); }
	.tag { display: inline-flex; align-items: center; gap: 5px; color: var(--accent-text); font-size: 11px; font-weight: 700; letter-spacing: 0.04em; text-transform: uppercase; }
	.main { display: grid; grid-template-columns: 40px minmax(0, 1fr); gap: 12px; align-items: start; }
	.ico { display: grid; place-items: center; width: 40px; height: 40px; border-radius: 50%; background: color-mix(in srgb, var(--accent-text) 16%, transparent); color: var(--accent-text); }
	.what { display: grid; gap: 3px; min-width: 0; }
	.what b { display: flex; align-items: center; flex-wrap: wrap; gap: 6px; font-size: 16px; font-weight: 700; overflow-wrap: anywhere; }
	.new-chip { padding: 1px 7px; border-radius: 999px; background: var(--accent); color: var(--on-accent); font-size: 11px; font-weight: 700; }
	.from { color: var(--dim-1); font-size: 12px; }
	.why { color: var(--dim-1); font-size: 13px; line-height: 1.45; overflow-wrap: anywhere; }
	.better { display: grid; grid-template-columns: 28px minmax(0, 1fr) auto; align-items: center; gap: 10px; width: 100%; min-height: 44px; padding: 6px 10px; border-radius: var(--r-md); background: color-mix(in srgb, var(--accent-text) 8%, transparent); color: var(--fg); font: inherit; font-size: 13px; text-align: left; }
	.bi { display: grid; place-items: center; width: 28px; height: 28px; border-radius: 50%; background: color-mix(in srgb, var(--accent-text) 14%, transparent); color: var(--accent-text); }
	.bt { min-width: 0; overflow-wrap: anywhere; }
	.bgo { color: var(--accent-text); font-weight: 700; white-space: nowrap; }
	.acts { display: flex; justify-content: flex-end; gap: 8px; }
	/* Under its row in the list: lined up with the name. */
	.inrow { margin: 0 12px 8px 60px; }
	@media (max-width: 899px) { .inrow { margin-left: 12px; } }
</style>
