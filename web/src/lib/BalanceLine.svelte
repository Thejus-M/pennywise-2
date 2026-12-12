<!-- One account's balance over the last 90 days (build step 9): a thin line,
     a touch shows the day's balance. -->
<script lang="ts">
	import { dayLabel } from './dates.ts';
	import { inr } from './money.ts';

	let { points }: { points: [string, number][] } = $props();

	const W = 300;
	const H = 36;
	const vals = $derived(points.map((p) => p[1]));
	const lo = $derived(Math.min(...vals));
	const hi = $derived(Math.max(...vals));
	const x = (i: number) => (i / Math.max(1, points.length - 1)) * W;
	const y = (v: number) => 2 + (1 - (v - lo) / Math.max(1, hi - lo)) * (H - 4);
	const d = $derived(points.map((p, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(p[1]).toFixed(1)}`).join(''));

	let hover = $state<number | null>(null);
	let svg = $state<SVGSVGElement>();
	function move(e: PointerEvent) {
		if (!svg) return;
		const r = svg.getBoundingClientRect();
		hover = Math.max(0, Math.min(points.length - 1, Math.round(((e.clientX - r.left) / r.width) * (points.length - 1))));
	}
</script>

{#if points.length > 1}
	<div class="bl">
		<!-- svelte-ignore a11y_no_static_element_interactions -->
		<svg
			bind:this={svg}
			viewBox="0 0 {W} {H}"
			preserveAspectRatio="none"
			role="img"
			aria-label="Balance over 90 days, from {inr(points[0][1])} to {inr(points[points.length - 1][1])}"
			onpointermove={move}
			onpointerdown={move}
			onpointerleave={() => (hover = null)}
		>
			<path d={d} vector-effect="non-scaling-stroke" />
			{#if hover !== null}<line x1={x(hover)} x2={x(hover)} y1="0" y2={H} vector-effect="non-scaling-stroke" />{/if}
		</svg>
		<span class="muted small num">
			{#if hover !== null}{dayLabel(points[hover][0])}: {inr(points[hover][1])}{:else}90 days: low {inr(lo, { short: true })} · high {inr(hi, { short: true })}{/if}
		</span>
	</div>
{/if}

<style>
	.bl {
		display: grid;
		gap: 2px;
		margin-top: var(--s-1);
	}
	svg {
		width: 100%;
		height: 36px;
		display: block;
		touch-action: pan-y;
	}
	path {
		fill: none;
		stroke: var(--accent-ink);
		stroke-width: 2;
		stroke-linejoin: round;
	}
	line {
		stroke: var(--muted);
		stroke-width: 1;
	}
</style>
