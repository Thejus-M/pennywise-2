<script lang="ts">
	// Placeholder blocks while the first data is on its way, the same size as
	// what replaces them, so the page does not jump. kind: "kpi" (a strip of
	// figures), "card" (a titled card with lines), "rows" (list rows).
	let { kind = 'card', rows = 5, height = 0 }: { kind?: 'kpi' | 'card' | 'rows'; rows?: number; height?: number } = $props();
</script>

<div class="sk {kind}" aria-hidden="true" style={height ? `min-height: ${height}px` : ''}>
	{#if kind === 'kpi'}
		{#each Array(rows) as _, i (i)}<div class="tile"><span class="bar w40"></span><span class="bar big w70"></span></div>{/each}
	{:else if kind === 'rows'}
		{#each Array(rows) as _, i (i)}
			<div class="row"><span class="dot"></span><span class="col"><span class="bar w60"></span><span class="bar w40 thin"></span></span><span class="bar w20"></span></div>
		{/each}
	{:else}
		<span class="bar w30 title"></span>
		{#each Array(rows) as _, i (i)}<span class="bar" style="width: {90 - ((i * 17) % 40)}%"></span>{/each}
	{/if}
</div>
<span class="sr-only" role="status">Loading…</span>

<style>
	.sk {
		border-radius: var(--r-lg);
		background: var(--surface);
		padding: 14px 16px;
		display: grid;
		gap: 12px;
	}
	.sk.kpi {
		grid-template-columns: repeat(auto-fit, minmax(120px, 1fr));
		gap: 1px;
		padding: 0;
		overflow: hidden;
		background: var(--sep);
	}
	.tile {
		display: grid;
		gap: 8px;
		padding: 12px 14px;
		background: var(--surface);
	}
	.row {
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 44px;
	}
	.col {
		flex: 1;
		display: grid;
		gap: 6px;
	}
	.dot {
		width: 36px;
		height: 36px;
		border-radius: 50%;
		flex: none;
		background: var(--track);
	}
	.bar {
		display: block;
		height: 12px;
		border-radius: var(--r-sm);
		background: var(--track);
		position: relative;
		overflow: hidden;
	}
	.bar.big {
		height: 20px;
	}
	.bar.thin {
		height: 9px;
	}
	.bar.title {
		height: 14px;
	}
	.w20 {
		width: 20%;
	}
	.w30 {
		width: 30%;
	}
	.w40 {
		width: 40%;
	}
	.w60 {
		width: 60%;
	}
	.w70 {
		width: 70%;
	}
	@media (prefers-reduced-motion: no-preference) {
		.bar::after,
		.dot {
			animation: pulse 1.4s ease-in-out infinite;
		}
		.bar::after {
			content: '';
			position: absolute;
			inset: 0;
			background: linear-gradient(90deg, transparent, rgb(var(--fg-rgb) / 0.06), transparent);
			transform: translateX(-100%);
			animation: shimmer 1.4s ease-in-out infinite;
		}
	}
	@keyframes shimmer {
		to {
			transform: translateX(100%);
		}
	}
	@keyframes pulse {
		50% {
			opacity: 0.6;
		}
	}
</style>
