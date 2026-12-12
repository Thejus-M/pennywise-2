<script lang="ts">
	// A small running-balance line for one account (AN5). Figures worked out
	// by txdb, not read from the statement, are named in the title.
	import { store, M } from '#lib/store.svelte.ts';
	import { balanceSeries } from '#lib/insights.ts';
	import { drawPath } from '#lib/motion.ts';

	let { accountId, days = 90, width = 120, height = 28 }: { accountId: string; days?: number; width?: number; height?: number } = $props();
	const s = $derived(balanceSeries(store.transactions, accountId, store.today, days));
	const vals = $derived(s.points.map((p) => p.balance));
	const lo = $derived(Math.min(...vals));
	const hi = $derived(Math.max(...vals));
	const path = $derived(
		s.points
			.map((p, i) => {
				const x = s.points.length > 1 ? (i / (s.points.length - 1)) * width : width / 2;
				const y = hi > lo ? height - 2 - ((p.balance - lo) / (hi - lo)) * (height - 4) : height / 2;
				return `${i ? 'L' : 'M'}${x.toFixed(1)},${y.toFixed(1)}`;
			})
			.join('')
	);
	const r = (n: number) => '₹' + M.formatGrouped(Math.round(n));
	const title = $derived(
		s.points.length
			? `Balance over ${days} days: low ${r(lo)}, high ${r(hi)}${s.derived ? ' · some figures worked out, not read from the statement' : ''}`
			: 'No balances in this period'
	);
</script>

{#if s.points.length > 1}
	<svg class="spark" viewBox="0 0 {width} {height}" {width} {height} role="img" aria-label={title}>
		<title>{title}</title>
		<path d={path} class:derived={s.derived} use:drawPath={{ duration: 900, key: accountId }} />
	</svg>
{:else}
	<span class="none" title={title}>–</span>
{/if}

<style>
	.spark {
		display: inline-block;
		vertical-align: middle;
		overflow: visible;
	}
	path {
		fill: none;
		stroke: var(--accent);
		stroke-width: 1.5;
		stroke-linejoin: round;
		vector-effect: non-scaling-stroke;
	}
	path.derived {
		stroke-dasharray: 3 2;
	}
	.none {
		color: var(--dim-4);
	}
</style>
