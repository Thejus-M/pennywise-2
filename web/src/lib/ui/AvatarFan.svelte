<script lang="ts">
	// The people on a bill as a row of round cards. Collapsed they overlap like a
	// hand of cards; on hover (mouse) or tap (phone) they slide apart in the same
	// row and each grows a name tag with its amount. Only the room it needs is
	// used: nothing floats and nothing below moves. A tap on a card picks that
	// person (the bill lights their parts); tap again to clear.
	import { M } from '#lib/store.svelte.ts';
	import { personInitials, splitColor } from '#lib/split/maths.ts';
	import { buzz } from '#lib/motion.ts';

	type P = { name: string; share: number | null; settled: boolean; items: number; names: string[] };
	let {
		people,
		active = $bindable(null)
	}: {
		people: P[];
		active?: string | null;
	} = $props();

	let open = $state(false);
	let root = $state<HTMLElement>();
	let inTimer: ReturnType<typeof setTimeout> | undefined;
	let outTimer: ReturnType<typeof setTimeout> | undefined;
	const order = $derived(people.map((p) => p.name));
	const rs = (n: number) => '₹' + M.formatGrouped(Math.round(Math.abs(Number(n) || 0) * 100) / 100);
	const ini = (n: string) => (n === 'You' ? 'Y' : personInitials(n));
	// Spread while open, or while someone is picked (the picked one must stay readable).
	const spread = $derived(open || !!active);

	function enter(e: PointerEvent) {
		if (e.pointerType !== 'mouse') return;
		clearTimeout(outTimer);
		inTimer = setTimeout(() => (open = true), 50);
	}
	function leave(e: PointerEvent) {
		if (e.pointerType !== 'mouse') return;
		clearTimeout(inTimer);
		outTimer = setTimeout(() => (open = false), 220);
	}
	function pick(n: string) {
		// Touch: the first tap only spreads the cards; the next one picks.
		if (!spread) {
			open = true;
			buzz('tap');
			return;
		}
		active = active === n ? null : n;
		buzz('tap');
	}
	function keys(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			open = false;
			active = null;
			return;
		}
		if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
		const els = [...(root?.querySelectorAll<HTMLElement>('.card') ?? [])];
		const at = els.indexOf(document.activeElement as HTMLElement);
		open = true;
		els[(at + (e.key === 'ArrowRight' ? 1 : -1) + els.length) % els.length]?.focus();
		e.preventDefault();
	}
	// Touch: a tap outside folds the cards back.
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
	<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
	<div class="fan" class:spread bind:this={root} onpointerenter={enter} onpointerleave={leave} onfocusin={() => (open = true)} onkeydown={keys} role="group" aria-label="People on this bill">
		{#each people as p, i (p.name)}
			{@const on = active === p.name}
			<button class="card" class:on class:dim={!!active && !on} style="--c: {splitColor(p.name, order)}; --i: {i}" aria-pressed={on}
				aria-label="{p.name}, {p.share != null ? rs(p.share) : p.items + ' items'}{p.settled ? ', paid back' : ''}. {on ? 'Clear' : 'Show their parts'}" onclick={() => pick(p.name)}>
				<span class="ring">{ini(p.name)}</span>
				<span class="tag" aria-hidden={!spread}>
					<span class="nm">{p.name === 'You' ? 'You' : p.name.split(' ')[0]}</span>
					<span class="amt num">{p.share != null ? rs(p.share) : p.items}{#if p.settled} ✓{/if}</span>
				</span>
			</button>
		{/each}
	</div>
{/if}

<style>
	.fan {
		display: inline-flex;
		align-items: center;
		min-width: 0;
		max-width: 100%;
		padding: 3px;
		overflow-x: auto;
		scrollbar-width: none;
		border-radius: 999px;
		background: var(--chip);
		transition: gap var(--t-slow) var(--ease-spring);
		gap: 0;
	}
	.fan::-webkit-scrollbar {
		display: none;
	}
	.fan.spread {
		gap: 4px;
	}
	.card {
		display: inline-flex;
		align-items: center;
		flex: none;
		min-height: 44px;
		padding: 0 0 0 0;
		border-radius: 999px;
		background: transparent;
		color: var(--fg);
		margin-left: -10px;
		position: relative;
		z-index: calc(20 - var(--i));
		transition: margin var(--t-slow) var(--ease-spring), background-color var(--t-fast) linear, opacity var(--t-fast) linear, transform var(--t-fast) var(--ease-settle);
	}
	.card:first-child {
		margin-left: 0;
	}
	.fan.spread .card {
		margin-left: 0;
		background: color-mix(in srgb, var(--c) 14%, transparent);
	}
	.card:active {
		transform: scale(0.96);
	}
	.card.on {
		background: color-mix(in srgb, var(--c) 34%, transparent);
		box-shadow: inset 0 0 0 1.5px var(--c);
	}
	.card.dim {
		opacity: 0.5;
	}
	.ring {
		display: inline-grid;
		place-items: center;
		width: 38px;
		height: 38px;
		margin: 3px;
		border-radius: 50%;
		background: var(--c);
		color: #fff;
		font-size: 12px;
		font-weight: 700;
		flex: none;
		box-shadow: 0 0 0 2px var(--chip);
	}
	/* The name tag grows out of the circle: the row only gets as wide as it must. */
	.tag {
		display: grid;
		max-width: 0;
		opacity: 0;
		overflow: hidden;
		white-space: nowrap;
		text-align: left;
		line-height: 1.15;
		transition: max-width var(--t-slow) var(--ease-spring), opacity var(--t-fast) linear, padding var(--t-slow) var(--ease-spring);
	}
	.fan.spread .tag {
		max-width: 9rem;
		opacity: 1;
		padding: 0 12px 0 2px;
		transition-delay: calc(var(--i) * 24ms), calc(var(--i) * 24ms), calc(var(--i) * 24ms);
	}
	.nm {
		font-size: 13px;
		font-weight: 650;
	}
	.amt {
		font-size: 12px;
		color: var(--dim-1);
	}
	@media (prefers-reduced-motion: reduce) {
		.fan,
		.card,
		.tag {
			transition: opacity var(--t-fast) linear;
		}
		.fan.spread .tag {
			transition-delay: 0ms;
		}
	}
</style>
