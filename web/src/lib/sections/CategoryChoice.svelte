<script lang="ts">
	// The category of a payment as a button; it opens the picker beside it (PC) or as a sheet (phone).
	import { Popover } from 'bits-ui';
	import CatIcon from '#lib/ui/CatIcon.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import CategoryPicker from './CategoryPicker.svelte';
	import { store, M } from '#lib/store.svelte.ts';

	let { t }: { t: any } = $props();
	let open = $state(false);
	let btn = $state<HTMLElement | null>(null);
	/** A friend is paid for many things: there the pick is for this payment only, until you say so. */
	const friend = () => store.people.some((p: any) => p.name.toLowerCase() === name.toLowerCase());
	let onlyThis = $state(false);
	const name = $derived(M.transactionDisplayName(t, store.merchantNames));
	const cat = $derived(store.categories.find((c: any) => c.name === t.category));
	const glyph = $derived(t.category ? M.subcategoryIcon(t.category, t.subcategory, store.categories) || M.categoryIcon(t.category, store.categories) : '');

	export function start() {
		onlyThis = friend();
		open = true;
	}
	function close() {
		open = false;
		btn?.focus();
	}
	function pick(category: string, sub: string) {
		close();
		void store.setCategory(t, category, sub, onlyThis);
	}
</script>

{#snippet face()}
	{#if t.category}<span class="ico" style="--c: {cat?.color || 'var(--accent)'}"><CatIcon {glyph} size={18} /></span>{/if}
	<span class="w">{t.category ? t.category : 'Choose a category'}{#if t.subcategory}<span class="sub">{' › '}{t.subcategory}</span>{/if}</span>
	<Icon name="down" size={14} />
{/snippet}
{#snippet picker(focus: 'field' | false)}
	<CategoryPicker amount={t.amount} current={t.category} sub={t.subcategory} txn={t} {focus} scope bind:onlyThis onpick={pick} onclose={close} />
{/snippet}

<button bind:this={btn} type="button" class="cat" class:none={!t.category} disabled={store.offline} aria-haspopup="dialog" aria-expanded={open} aria-label="Category: {t.category ? `${t.category}${t.subcategory ? ', ' + t.subcategory : ''}` : 'none'}. Change" onclick={() => (open ? close() : start())}>{@render face()}</button>
{#if store.wide}
	<Popover.Root bind:open>
		<Popover.Portal>
			<Popover.Content class="cat-pop" customAnchor={btn} sideOffset={6} align="start" collisionPadding={12} escapeKeydownBehavior="ignore" onOpenAutoFocus={(e) => e.preventDefault()} onCloseAutoFocus={(e) => e.preventDefault()} onInteractOutside={(e) => { if (btn?.contains(e.target as Node)) e.preventDefault(); }}>
				{@render picker('field')}
			</Popover.Content>
		</Popover.Portal>
	</Popover.Root>
{:else if open}
	<Sheet title="Category" sub={name} onclose={close}><div class="tall">{@render picker(false)}</div></Sheet>
{/if}

<style>
	.cat { display: inline-flex; align-items: center; gap: 8px; max-width: 100%; min-height: 36px; padding: 4px 12px; border-radius: var(--r-md); background: var(--chip); font-size: 14px; font-weight: 600; text-align: left; }
	@media (hover: hover) { .cat:hover:not(:disabled) { background: var(--chip-hover); } }
	.cat.none { background: var(--pending-container); color: var(--pending); }
	.w { min-width: 0; overflow-wrap: anywhere; }
	.sub { font-weight: 500; }
	.ico { display: grid; color: color-mix(in srgb, var(--c) 70%, var(--fg)); }
	@media (pointer: coarse) { .cat { position: relative; min-height: 36px; } .cat::after { content: ''; position: absolute; inset: -4px 0; } }
	:global(.cat-pop) { --picker-bg: var(--raised); z-index: var(--z-notice); width: 380px; max-width: calc(100vw - 24px); max-height: min(540px, 72vh); overflow-y: auto; overscroll-behavior: contain; padding: 12px 12px 4px; border-radius: var(--r-lg); background: var(--raised); box-shadow: var(--elev), inset 0 0 0 1px var(--hairline); }
	.tall { min-height: 62dvh; } /* the sheet stays still while the search finds more or less */
	:global(.sheet) { --picker-bg: var(--raised); }
</style>
