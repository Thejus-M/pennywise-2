<script lang="ts">
	// The one ⋯ menu: the less used actions, each with its icon and its name.
	// The ones that throw something away have to be held; a short tap says so.
	import { untrack } from 'svelte';
	import Icon, { type IconName } from '#lib/ui/Icon.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import { float } from '#lib/float.ts';
	import { holdConfirm, popIn } from '#lib/motion.ts';

	export type MenuItem = { icon: IconName; label: string; run: () => void; /** Has to be held. The words after a short tap. */ ask?: string; danger?: boolean; disabled?: boolean };
	let { items, up = false, icon = 'more', label = 'More', disabled = false }: { items: MenuItem[]; up?: boolean; icon?: IconName; label?: string; disabled?: boolean } = $props();
	let open = $state(false);
	let armed = $state(-1);
	let root = $state<HTMLElement>();
	let menu = $state<HTMLElement>();

	function toggle() {
		open = !open;
		armed = -1;
	}
	function close(back = true) {
		open = false;
		if (back) root?.querySelector<HTMLElement>('button')?.focus();
	}
	$effect(() => {
		if (open) untrack(() => menu?.querySelector<HTMLElement>('button:not(:disabled)')?.focus());
	});
	function pick(m: MenuItem) {
		close();
		m.run();
	}
	/** Only an item with `ask` has to be held. */
	function hold(node: HTMLElement, [m, i]: [MenuItem, number]) {
		const h = m.ask ? holdConfirm(node, { onConfirm: () => pick(m), onShort: () => (armed = i) }) : null;
		return { destroy: () => h?.destroy() };
	}
	function keys(e: KeyboardEvent) {
		if (!open) return;
		if (e.key === 'Escape') {
			e.stopPropagation();
			e.preventDefault();
			close();
		} else if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
			e.preventDefault();
			e.stopPropagation();
			const all = [...(menu?.querySelectorAll<HTMLElement>('button:not(:disabled)') ?? [])];
			const i = all.indexOf(document.activeElement as HTMLElement) + (e.key === 'ArrowDown' ? 1 : -1);
			all[(i + all.length) % all.length]?.focus();
		} else if (e.key === 'Tab') close(false);
	}
</script>

<svelte:window onpointerdown={(e) => { if (open && !root?.contains(e.target as Node)) close(false); }} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="menu-host" bind:this={root} onkeydown={keys}>
	<IconBtn {icon} {label} {disabled} tip={up ? 'top' : 'left'} on={open || undefined} onclick={toggle} />
	{#if open}
		<div class="menu" class:up role="menu" bind:this={menu} use:float={{ up }} in:popIn={{ duration: 160, scale: 0.96 }}>
			{#each items as m, i (m.label)}
				<button type="button" role="menuitem" class:danger={m.danger} class:armed={armed === i} disabled={m.disabled} use:hold={[m, i]} onclick={() => pick(m)}>
					<Icon name={m.icon} size={17} /><span>{armed === i ? m.ask : m.label}</span>
				</button>
			{/each}
		</div>
	{/if}
</div>

<style>
	.menu-host { position: relative; flex: none; }
	.menu { position: fixed; inset: auto; margin: 0; border: 0; color: inherit; overflow: visible; width: max-content; min-width: 210px; max-width: min(300px, 86vw); padding: 6px; border-radius: var(--r-lg); background: var(--raised); box-shadow: var(--elev), inset 0 0 0 1px var(--hairline); }
	.menu button { width: 100%; display: flex; align-items: center; gap: 11px; min-height: 40px; padding: 8px 11px; border-radius: var(--r-md); font-size: 14px; font-weight: 600; text-align: left; }
	.menu.up button { min-height: 46px; }
	.menu button :global(svg) { color: var(--dim-2); }
	.menu button:focus-visible { background: var(--fill-hover); }
	@media (hover: hover) { .menu button:hover:not(:disabled) { background: var(--fill-hover); } }
	.menu button:disabled { opacity: 0.45; }
	.menu .danger, .menu .danger :global(svg) { color: var(--debit); }
	.menu .armed { background: var(--debit-container); color: var(--debit); }
	.menu .armed :global(svg) { color: inherit; }
</style>
