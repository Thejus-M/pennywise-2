<script lang="ts">
	// The people on a bill: a stack of round avatars at the right of the title.
	// Mouse: move over the stack and each person pops up in a floating list with
	// the items they had; click one to light their items on the bill. Touch: tap
	// the stack, tap a person. The list floats, so nothing below it moves.
	import { M } from '#lib/store.svelte.ts';
	import { personInitials, splitColor } from '#lib/split/maths.ts';
	import { buzz, fanOut } from '#lib/motion.ts';

	type P = { name: string; share: number | null; settled: boolean; items: number; names: string[] };
	let {
		people,
		active = $bindable(null),
		onmark
	}: {
		people: P[];
		active?: string | null;
		/** Paid back / not paid back for a person on the payment's split. */
		onmark?: (name: string, settled: boolean) => void;
	} = $props();

	let open = $state(false);
	let root = $state<HTMLElement>();
	let inTimer: ReturnType<typeof setTimeout> | undefined;
	let outTimer: ReturnType<typeof setTimeout> | undefined;
	const order = $derived(people.map((p) => p.name));
	const rs = (n: number) => '₹' + M.formatGrouped(Math.round(Math.abs(Number(n) || 0) * 100) / 100);
	const ini = (n: string) => (n === 'You' ? 'Y' : personInitials(n));
	const shown = $derived(people.slice(0, 4));
	const more = $derived(people.length - 4);
	const itemLine = (p: P) => (p.names.length > 3 ? p.names.slice(0, 3).join(', ') + ` +${p.names.length - 3}` : p.names.join(', '));

	// Hover intent: open a moment after the pointer arrives, close a moment after
	// it leaves, so the pointer can cross the small gap to the list.
	function enter(e: PointerEvent) {
		if (e.pointerType !== 'mouse') return;
		clearTimeout(outTimer);
		inTimer = setTimeout(() => (open = true), 60);
	}
	function leave(e: PointerEvent) {
		if (e.pointerType !== 'mouse') return;
		clearTimeout(inTimer);
		outTimer = setTimeout(() => (open = false), 160);
	}
	function toggle(e: MouseEvent) {
		// A mouse click on the stack keeps it open (hover already opened it); touch toggles.
		if ((e as PointerEvent).pointerType === 'mouse' && open) return;
		open = !open;
		buzz('tap');
	}
	function pick(n: string) {
		active = active === n ? null : n;
		buzz('tap');
	}
	function keys(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			open = false;
			(root?.querySelector('.stack') as HTMLElement | null)?.focus();
			return;
		}
		if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
		const els = [...(root?.querySelectorAll<HTMLElement>('.person') ?? [])];
		const at = els.indexOf(document.activeElement as HTMLElement);
		els[(at + (e.key === 'ArrowDown' ? 1 : -1) + els.length) % els.length]?.focus();
		e.preventDefault();
	}
	// Touch: a tap outside closes the list.
	$effect(() => {
		if (!open) return;
		const away = (e: PointerEvent) => {
			if (root && !root.contains(e.target as Node)) open = false;
		};
		addEventListener('pointerdown', away);
		return () => removeEventListener('pointerdown', away);
	});
</script>

{#if people.length > 0}
	<div class="fan" bind:this={root} onpointerenter={enter} onpointerleave={leave} onkeydown={keys} role="presentation">
		<button class="stack" class:lit={!!active} aria-haspopup="menu" aria-expanded={open} aria-label="{people.length} people on this bill. Show who had what" onclick={toggle}>
			<span class="avs" aria-hidden="true">
				{#each shown as p, i (p.name)}
					<span class="av" style="--c: {splitColor(p.name, order)}; --i: {i}">{ini(p.name)}</span>
				{/each}
				{#if more > 0}<span class="av more" style="--c: var(--surface); --i: 4">+{more}</span>{/if}
			</span>
		</button>

		{#if open}
			<ul class="pop" role="menu" aria-label="Who had what">
				{#each people as p, i (p.name)}
					<li in:fanOut={{ i, axis: 'y', gap: 10, step: 30, duration: 300 }} role="none">
						<button class="person" role="menuitemradio" aria-checked={active === p.name} class:on={active === p.name} style="--c: {splitColor(p.name, order)}" onclick={() => pick(p.name)}>
							<span class="ring">{ini(p.name)}</span>
							<span class="who">
								<span class="nm">{p.name}</span>
								<span class="its">{p.names.length ? itemLine(p) : 'No items'}</span>
							</span>
							<span class="amt num">{p.share != null ? rs(p.share) : `${p.items}`}{#if p.settled} ✓{/if}</span>
						</button>
						{#if onmark && p.name !== 'You' && p.share != null}
							<button class="paid" onclick={() => onmark(p.name, !p.settled)}>{p.settled ? 'Paid back ✓ · Undo' : 'Mark paid back'}</button>
						{/if}
					</li>
				{/each}
				{#if active}<li class="clear"><button class="link" onclick={() => (active = null)}>Clear highlight</button></li>{/if}
			</ul>
		{/if}
	</div>
{/if}

<style>
	.fan {
		position: relative;
		margin-left: auto;
	}
	.stack {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		min-height: 44px;
		padding: 4px 8px 4px 6px;
		border-radius: 999px;
		background: var(--chip);
		color: var(--fg);
		transition: transform var(--t-fast) var(--ease-settle);
	}
	.stack:active {
		transform: scale(0.96);
	}
	.stack.lit {
		outline: 2px solid var(--accent);
		outline-offset: -2px;
	}
	.avs {
		display: inline-flex;
	}
	.av,
	.ring {
		display: inline-grid;
		place-items: center;
		width: 30px;
		height: 30px;
		border-radius: 50%;
		background: var(--c);
		color: #fff;
		font-size: 12px;
		font-weight: 700;
		flex: none;
	}
	.av {
		margin-left: -9px;
		border: 2px solid var(--bg);
		position: relative;
		z-index: calc(10 - var(--i));
	}
	.av:first-child {
		margin-left: 0;
	}
	.av.more {
		color: var(--fg);
	}
	/* Floating: over the bill, never pushing it. */
	.pop {
		position: absolute;
		z-index: 30;
		top: calc(100% + 4px);
		right: 0;
		display: grid;
		gap: 2px;
		width: max-content;
		min-width: 240px;
		max-width: min(340px, calc(100vw - 32px));
		margin: 0;
		padding: 6px;
		list-style: none;
		border-radius: 16px;
		background: var(--raised);
		box-shadow: 0 10px 30px rgb(0 0 0 / 0.4), 0 2px 6px rgb(0 0 0 / 0.25);
		transform-origin: top right;
	}
	.pop::before {
		/* bridges the gap so the pointer does not leave the fan on its way down */
		content: '';
		position: absolute;
		inset: -8px 0 auto 0;
		height: 8px;
	}
	.person {
		display: grid;
		grid-template-columns: auto minmax(0, 1fr) auto;
		align-items: center;
		gap: 10px;
		width: 100%;
		min-height: 48px;
		padding: 4px 10px 4px 5px;
		border-radius: 12px;
		text-align: left;
		color: var(--fg);
		transition: background-color var(--t-fast) linear, transform var(--t-fast) var(--ease-settle);
	}
	@media (hover: hover) {
		.person:hover {
			background: var(--press, rgb(127 127 127 / 0.12));
		}
	}
	.person:active {
		transform: scale(0.98);
	}
	.person.on {
		background: color-mix(in srgb, var(--c) 24%, transparent);
	}
	.who {
		display: grid;
		min-width: 0;
	}
	.nm {
		font-size: 14px;
		font-weight: 650;
	}
	.its {
		font-size: 12px;
		color: var(--dim-1);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.amt {
		font-size: 13px;
		color: var(--dim-1);
	}
	.paid,
	.clear button {
		margin: 0 0 4px 48px;
		font-size: 12px;
		color: var(--accent-ink, var(--accent));
		min-height: 32px;
	}
	.clear {
		text-align: center;
	}
	.clear button {
		margin: 0;
	}
</style>
