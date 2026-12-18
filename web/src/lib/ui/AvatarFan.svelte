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

	// One card is open at a time: the circles before it slide left, the circles
	// after it slide right, and its name and amount open in the gap between.
	let hover = $state<number | null>(null);
	let tapped = $state<number | null>(null);
	let root = $state<HTMLElement>();
	let outTimer: ReturnType<typeof setTimeout> | undefined;
	const order = $derived(people.map((p) => p.name));
	const rs = (n: number) => '₹' + M.formatGrouped(Math.round(Math.abs(Number(n) || 0) * 100) / 100);
	const ini = (n: string) => (n === 'You' ? 'Y' : personInitials(n));
	const pickedAt = $derived(active ? people.findIndex((p) => p.name === active) : -1);
	const openAt = $derived(hover ?? (pickedAt >= 0 ? pickedAt : tapped));

	function enter(e: PointerEvent, i: number) {
		if (e.pointerType !== 'mouse') return;
		clearTimeout(outTimer);
		hover = i;
	}
	function leave(e: PointerEvent) {
		if (e.pointerType !== 'mouse') return;
		clearTimeout(outTimer);
		outTimer = setTimeout(() => (hover = null), 200);
	}
	function pick(i: number) {
		const n = people[i].name;
		if (active === n) {
			active = null;
			tapped = null;
		} else {
			active = n;
			tapped = i;
		}
		hover = null;
		buzz('tap');
	}
	function keys(e: KeyboardEvent) {
		if (e.key === 'Escape') {
			hover = null;
			tapped = null;
			active = null;
			return;
		}
		if (e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') return;
		const els = [...(root?.querySelectorAll<HTMLElement>('.card') ?? [])];
		const at = els.indexOf(document.activeElement as HTMLElement);
		const next = (at + (e.key === 'ArrowRight' ? 1 : -1) + els.length) % els.length;
		els[next]?.focus();
		hover = next;
		e.preventDefault();
	}
	// A tap or click outside folds the cards back.
	$effect(() => {
		if (tapped == null && active == null && hover == null) return;
		const away = (e: PointerEvent) => {
			if (root && !root.contains(e.target as Node)) {
				hover = null;
				tapped = null;
			}
		};
		addEventListener('pointerdown', away);
		return () => removeEventListener('pointerdown', away);
	});
</script>

{#if people.length > 0}
	<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
	<div class="fan" class:isopen={openAt != null} bind:this={root} onpointerleave={leave} onfocusout={(e) => { if (!root?.contains(e.relatedTarget as Node)) hover = null; }} onkeydown={keys} role="group" aria-label="People on this bill">
		{#each people as p, i (p.name)}
			{@const on = active === p.name}
			{@const here = openAt === i}
			<button class="card" class:here class:on class:left={openAt != null && i === openAt - 1} class:right={openAt != null && i === openAt + 1} class:dim={!!active && !on}
				style="--c: {splitColor(p.name, order)}; --i: {i}" aria-pressed={on} onpointerenter={(e) => enter(e, i)} onfocus={() => (hover = i)}
				aria-label="{p.name}, {p.share != null ? rs(p.share) : p.items + ' items'}{p.settled ? ', paid back' : ''}. {on ? 'Clear' : 'Show their parts'}" onclick={() => pick(i)}>
				<span class="ring">{ini(p.name)}</span>
				<span class="tag" aria-hidden={!here}>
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
	}
	.fan::-webkit-scrollbar {
		display: none;
	}
	.card {
		display: inline-flex;
		align-items: center;
		flex: none;
		min-height: 44px;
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
	/* The gap: neighbours of the open card step away from it, to each side. */
	.card.here {
		margin-left: 8px;
		margin-right: 4px;
		background: color-mix(in srgb, var(--c) 18%, transparent);
	}
	.card.here:first-child {
		margin-left: 0;
	}
	.card.right {
		margin-left: 8px;
	}
	.card:active {
		transform: scale(0.96);
	}
	.card.on {
		background: color-mix(in srgb, var(--c) 34%, transparent);
		box-shadow: inset 0 0 0 1.5px var(--c);
	}
	.card.dim:not(.here) {
		opacity: 0.55;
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
	/* Only the open card's name grows, in the gap; the rest stay plain circles. */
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
	.card.here .tag {
		max-width: 9rem;
		opacity: 1;
		padding: 0 12px 0 2px;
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
		.card,
		.tag {
			transition: opacity var(--t-fast) linear;
		}
	}
</style>
