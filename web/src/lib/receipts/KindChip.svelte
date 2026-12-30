<script lang="ts">
	// What the photo is. A tap opens the six kinds; another one asks once in the
	// same row, then the photo is read again as that.
	import { untrack } from 'svelte';
	import { store } from '#lib/store.svelte.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { float } from '#lib/float.ts';
	import { holdConfirm, popIn } from '#lib/motion.ts';
	import { KINDS, kindOf, type KindId } from './kinds.ts';

	let { receipt, busy = false }: { receipt: any; busy?: boolean } = $props();
	const k = $derived(kindOf(receipt));
	const fixed = $derived(busy || receipt.scanning || !receipt.storedPath || store.offline);
	const unsure = $derived(!receipt.kindSure && !fixed);
	let open = $state(false);
	let armed = $state<KindId | ''>('');
	let root = $state<HTMLElement>();
	let menu = $state<HTMLElement>();
	const rows = () => [...(menu?.querySelectorAll<HTMLElement>('button') ?? [])];
	function close(back = true) {
		open = false;
		if (back) root?.querySelector<HTMLElement>('button')?.focus();
	}
	$effect(() => {
		if (open) untrack(() => rows()[KINDS.findIndex((x) => x.id === k.id)]?.focus());
	});
	$effect(() => {
		void receipt.id;
		open = false;
	});
	function pick(id: KindId) {
		if (id === k.id && !unsure) return close();
		close();
		// The kind it was read as is right: nothing to read again.
		if (id === k.id) void store.keepBillKind(receipt.id, id);
		else void store.setBillKind(receipt.id, id);
	}
	/** Another kind is a new reading: it has to be held. */
	function hold(node: HTMLElement, id: KindId) {
		const h = id !== k.id ? holdConfirm(node, { onConfirm: () => pick(id), onShort: () => (armed = id) }) : null;
		return { destroy: () => h?.destroy() };
	}
	function keys(e: KeyboardEvent) {
		if (!open) return;
		if (e.key === 'Escape') close();
		else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			const all = rows();
			all[(all.indexOf(document.activeElement as HTMLElement) + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length]?.focus();
		} else {
			if (e.key === 'Tab') close(false);
			return;
		}
		e.preventDefault();
		e.stopPropagation();
	}
</script>

<svelte:window onpointerdown={(e) => { if (open && !root?.contains(e.target as Node)) close(false); }} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="host" bind:this={root} onkeydown={keys}>
	{#if fixed}<span class="chip plain"><Icon name={k.icon} size={14} />{k.label}</span>
	{:else}
		<button type="button" class="chip" class:unsure aria-haspopup="menu" aria-expanded={open} aria-label="Kind of photo: {k.label}{unsure ? ', not sure' : ''}. Change" onclick={() => { open = !open; armed = ''; }}>
			<Icon name={k.icon} size={14} />{k.label}{unsure ? '?' : ''}<Icon name="down" size={12} />
		</button>
	{/if}
	{#if open}
		<div class="menu" role="menu" aria-label="What is this photo?" bind:this={menu} use:float={{ side: 'left' }} in:popIn={{ duration: 160, scale: 0.96 }}>
			{#each KINDS as x (x.id)}
				<button type="button" role="menuitemradio" aria-checked={x.id === k.id} class:armed={armed === x.id} use:hold={x.id} onclick={() => pick(x.id)}>
					<Icon name={x.icon} size={17} /><span>{armed === x.id ? 'Hold to read it again as this' : x.id === k.id && unsure ? `Yes, a ${k.label.toLowerCase()}` : (x.pick ?? x.label)}</span>{#if x.id === k.id && !unsure}<Icon name="check" size={15} />{/if}
				</button>
			{/each}
		</div>
	{/if}
</div>

<style>
	.host { position: relative; flex: none; }
	.chip { position: relative; display: inline-flex; align-items: center; gap: 6px; min-height: 28px; padding: 0 9px; border-radius: var(--r-pill); background: var(--chip); font-size: 13px; font-weight: 700; color: var(--dim-1); white-space: nowrap; }
	button.chip::after { content: ''; position: absolute; inset: -8px 0; }
	@media (hover: hover) { button.chip:hover { background: var(--chip-hover); color: var(--fg); } }
	.plain { background: none; padding: 0 2px; }
	.unsure { background: color-mix(in srgb, var(--pending) 15%, transparent); color: var(--pending); }
	.menu { position: fixed; inset: auto; margin: 0; border: 0; color: inherit; overflow: visible; width: max-content; min-width: 220px; padding: 6px; border-radius: var(--r-lg); background: var(--raised); box-shadow: var(--elev), inset 0 0 0 1px var(--hairline); transform-origin: top left; }
	.menu button { width: 100%; display: flex; align-items: center; gap: 11px; min-height: 40px; padding: 8px 11px; border-radius: var(--r-md); font-size: 14px; font-weight: 600; text-align: left; }
	.menu span { flex: 1; }
	.menu button :global(svg) { color: var(--dim-2); }
	.menu button:focus-visible { background: var(--fill-hover); }
	@media (hover: hover) { .menu button:hover { background: var(--fill-hover); } }
	.menu .armed { background: var(--accent-container); color: var(--accent-text); }
	.menu .armed :global(svg) { color: inherit; }
	@media (pointer: coarse) { .menu button { min-height: 46px; } }
</style>
