<script lang="ts">
	// The people on a bill: a stack of round avatars with the names beside it.
	// Tap the stack and the avatars fan out into a row with names and amounts.
	// Tap a person to highlight what they had on the bill (it never edits).
	import { M } from '#lib/store.svelte.ts';
	import { personInitials, splitColor } from '#lib/split/maths.ts';
	import { buzz, fanOut } from '#lib/motion.ts';
	import { slide } from 'svelte/transition';

	type P = { name: string; share: number | null; settled: boolean; items: number };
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
	const order = $derived(people.map((p) => p.name));
	const rs = (n: number) => '₹' + M.formatGrouped(Math.round(Math.abs(Number(n) || 0) * 100) / 100);
	const ini = (n: string) => (n === 'You' ? 'Y' : personInitials(n));
	const shown = $derived(people.slice(0, 4));
	const label = $derived.by(() => {
		const first = people.slice(0, 2).map((p) => p.name);
		const more = people.length - first.length;
		return first.join(', ') + (more > 0 ? ` +${more}` : '');
	});
	const cur = $derived(people.find((p) => p.name === active) ?? null);

	function toggle() {
		open = !open;
		if (!open) active = null;
		buzz('tap');
	}
	function pick(n: string) {
		active = active === n ? null : n;
		buzz('tap');
	}
</script>

{#if people.length > 0}
	<div class="fan" class:open>
		<button class="stack" aria-expanded={open} aria-label="{people.length} people on this bill. {open ? 'Close' : 'Show who had what'}" onclick={toggle}>
			<span class="avs" aria-hidden="true">
				{#each shown as p, i (p.name)}
					<span class="av" style="--c: {splitColor(p.name, order)}; --i: {i}">{ini(p.name)}</span>
				{/each}
			</span>
			<span class="lbl">{label}</span>
			<svg class="chev" viewBox="0 0 24 24" aria-hidden="true"><path d="m7 10 5 5 5-5" /></svg>
		</button>

		{#if open}
			<ul class="spread" transition:slide={{ duration: 180 }}>
				{#each people as p, i (p.name)}
					<li in:fanOut={{ i }}>
						<button class="person" class:on={active === p.name} class:dim={!!active && active !== p.name} aria-pressed={active === p.name} style="--c: {splitColor(p.name, order)}" onclick={() => pick(p.name)}>
							<span class="ring">{ini(p.name)}</span>
							<span class="nm">{p.name}</span>
							<span class="amt num">{p.share != null ? rs(p.share) : `${p.items} item${p.items === 1 ? '' : 's'}`}{#if p.settled} ✓{/if}</span>
						</button>
					</li>
				{/each}
			</ul>
			{#if cur}
				<p class="detail" transition:slide={{ duration: 140 }}>
					<b>{cur.name}</b> had {cur.items} item{cur.items === 1 ? '' : 's'}{cur.share != null ? ` · ${rs(cur.share)}` : ''}.
					{#if onmark && cur.name !== 'You' && cur.share != null}
						{#if cur.settled}<button class="link" onclick={() => onmark(cur.name, false)}>Paid back ✓ · Undo</button>
						{:else}<button class="link" onclick={() => onmark(cur.name, true)}>Mark paid back</button>{/if}
					{/if}
					<button class="link" onclick={() => (active = null)}>Clear</button>
				</p>
			{/if}
		{/if}
	</div>
{/if}

<style>
	.fan {
		display: grid;
		gap: 8px;
		min-width: 0;
	}
	.stack {
		display: inline-flex;
		align-items: center;
		gap: 10px;
		justify-self: start;
		max-width: 100%;
		min-height: 44px;
		padding: 4px 12px 4px 6px;
		border-radius: 999px;
		background: var(--chip);
		color: var(--fg);
	}
	.avs {
		display: inline-flex;
	}
	.av,
	.ring {
		display: inline-grid;
		place-items: center;
		width: 32px;
		height: 32px;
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
	.lbl {
		font-size: 13px;
		font-weight: 600;
		white-space: nowrap;
		overflow: hidden;
		text-overflow: ellipsis;
	}
	.chev {
		width: 16px;
		height: 16px;
		fill: none;
		stroke: var(--dim-2);
		stroke-width: 2;
		stroke-linecap: round;
		flex: none;
		transition: transform var(--t-slow) var(--ease-spring);
	}
	.fan.open .chev {
		transform: rotate(180deg);
	}
	.spread {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.person {
		display: inline-flex;
		align-items: center;
		gap: 8px;
		min-height: 44px;
		padding: 4px 12px 4px 5px;
		border-radius: 999px;
		border: 1px solid color-mix(in srgb, var(--c) 45%, transparent);
		background: color-mix(in srgb, var(--c) 14%, transparent);
		color: var(--fg);
		font-size: 13px;
		transition: opacity var(--t-fast) linear, background-color var(--t-fast) linear, transform var(--t-fast) var(--ease-settle);
	}
	.person.on {
		background: color-mix(in srgb, var(--c) 32%, transparent);
		border-color: var(--c);
	}
	.person.dim {
		opacity: 0.45;
	}
	.person:active {
		transform: scale(0.96);
	}
	.nm {
		font-weight: 650;
	}
	.amt {
		color: var(--dim-1);
		font-size: 12px;
	}
	.detail {
		margin: 0;
		font-size: 13px;
		color: var(--dim-1);
		display: flex;
		flex-wrap: wrap;
		gap: 4px 12px;
		align-items: center;
	}
	@media (prefers-reduced-motion: reduce) {
		.chev {
			transition: none;
		}
	}
</style>
