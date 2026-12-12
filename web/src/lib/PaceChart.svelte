<!-- Spend so far this month against the usual pace (build step 9). Two lines,
     one axis: the month's cumulative spend (solid, accent) and the median of
     the three months before (dashed, muted). Both are named at their ends; a
     crosshair shows the day's values. -->
<script lang="ts">
	import { inr } from './money.ts';

	let { spend, pace, days, month }: { spend: number[]; pace: number[]; days: number; month: string } = $props();

	const W = 340;
	const H = 150;
	const PAD = { l: 4, r: 4, t: 12, b: 20 };
	const max = $derived(Math.max(1, ...spend, ...pace));
	const x = (i: number) => PAD.l + (i / Math.max(1, days - 1)) * (W - PAD.l - PAD.r);
	const y = (v: number) => PAD.t + (1 - v / max) * (H - PAD.t - PAD.b);
	const path = (v: number[]) => v.map((n, i) => `${i ? 'L' : 'M'}${x(i).toFixed(1)},${y(n).toFixed(1)}`).join('');

	let hover = $state<number | null>(null);
	let svg = $state<SVGSVGElement>();

	function move(e: PointerEvent) {
		if (!svg) return;
		const r = svg.getBoundingClientRect();
		const px = ((e.clientX - r.left) / r.width) * W;
		hover = Math.max(0, Math.min(days - 1, Math.round(((px - PAD.l) / (W - PAD.l - PAD.r)) * (days - 1))));
	}
	const today = $derived(spend.length - 1);
	const shown = $derived(hover ?? today);
	const diff = $derived(today >= 0 && pace.length ? spend[today] - pace[today] : null);
	const dayName = (i: number) => {
		const d = new Date(`${month}-${String(i + 1).padStart(2, '0')}T00:00:00`);
		return d.toLocaleDateString('en-IN', { day: 'numeric', month: 'short' });
	};
</script>

<figure class="pace">
	<figcaption class="spread">
		<span class="title">Spend by day, against your usual pace</span>
	</figcaption>
	{#if diff !== null}
		<p class="small" class:over={diff > 0}>
			{diff > 0 ? `${inr(diff, { short: true })} more` : `${inr(-diff, { short: true })} less`} than usual by {dayName(today)}
		</p>
	{/if}
	<!-- svelte-ignore a11y_no_static_element_interactions -->
	<svg
		bind:this={svg}
		viewBox="0 0 {W} {H}"
		role="img"
		aria-label="Spend so far {inr(spend[today] ?? 0)}; usual by now {inr(pace[today] ?? 0)}"
		onpointermove={move}
		onpointerdown={move}
		onpointerleave={() => (hover = null)}
	>
		<line class="base" x1={PAD.l} x2={W - PAD.r} y1={H - PAD.b} y2={H - PAD.b} />
		{#if pace.length}<path class="usual" d={path(pace)} />{/if}
		{#if spend.length}<path class="now" d={path(spend)} />{/if}
		{#if spend.length}<circle class="dot" cx={x(today)} cy={y(spend[today])} r="4" />{/if}
		{#if hover !== null}
			<line class="cross" x1={x(hover)} x2={x(hover)} y1={PAD.t} y2={H - PAD.b} />
		{/if}
		<text class="tick" x={PAD.l} y={H - 4}>1</text>
		<text class="tick" x={W - PAD.r} y={H - 4} text-anchor="end">{days}</text>
	</svg>
	<div class="legend small">
		<span><i class="k now"></i>This month {spend[Math.min(shown, today)] !== undefined ? inr(spend[Math.min(shown, today)], { short: true }) : ''}</span>
		{#if pace.length}<span><i class="k usual"></i>Usual {inr(pace[shown], { short: true })}</span>{/if}
		<span class="muted">{dayName(shown)}</span>
	</div>
	{#if !pace.length}<p class="muted small">The usual pace shows once there is an earlier month.</p>{/if}
</figure>

<style>
	.pace {
		margin: 0;
		display: grid;
		gap: var(--s-1);
	}
	.title {
		font-weight: 650;
	}
	.over {
		color: var(--warn);
	}
	svg {
		width: 100%;
		height: auto;
		touch-action: pan-y;
		display: block;
	}
	.base {
		stroke: var(--line);
		stroke-width: 1;
	}
	.now {
		fill: none;
		stroke: var(--accent-ink);
		stroke-width: 2;
		stroke-linejoin: round;
	}
	.usual {
		fill: none;
		stroke: var(--muted);
		stroke-width: 2;
		stroke-dasharray: 4 4;
	}
	.dot {
		fill: var(--accent-ink);
		stroke: var(--bg);
		stroke-width: 2;
	}
	.cross {
		stroke: var(--muted);
		stroke-width: 1;
	}
	.tick {
		fill: var(--muted);
		font-size: 10px;
	}
	.legend {
		display: flex;
		gap: var(--s-3);
		flex-wrap: wrap;
	}
	.k {
		display: inline-block;
		width: 14px;
		height: 0;
		margin-right: 6px;
		vertical-align: middle;
		border-top: 2px solid var(--accent-ink);
	}
	.k.usual {
		border-top: 2px dashed var(--muted);
	}
</style>
