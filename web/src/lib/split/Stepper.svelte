<!-- −  value  + for one person on one bill line (like the widget's SplitStepper):
     steps by `step`; the number can also be typed. -->
<script lang="ts">
	let { value, step = 1, unit = '', label, onset }: { value: number; step?: number; unit?: string; label: string; onset: (v: number) => void } = $props();
	const shown = $derived(Math.round(value * 100) / 100);
</script>

<span class="stepper" role="group" aria-label={label}>
	<button type="button" aria-label="Less for {label}" onclick={() => onset(Math.max(0, shown - step))}>−</button>
	<input
		inputmode="decimal"
		value={shown}
		aria-label={label}
		onchange={(e) => onset(Number((e.currentTarget as HTMLInputElement).value.replace(/[,₹%\s]/g, '')) || 0)}
	/>{#if unit}<span class="u">{unit}</span>{/if}
	<button type="button" aria-label="More for {label}" onclick={() => onset(shown + step)}>+</button>
</span>

<style>
	.stepper {
		display: inline-flex;
		align-items: center;
		border: 1px solid var(--line);
		border-radius: 999px;
		overflow: hidden;
	}
	button {
		width: 36px;
		min-height: 36px;
		padding: 0;
		background: none;
		color: var(--fg);
		font-size: 1.1rem;
	}
	input {
		width: 4.2em;
		min-height: 36px;
		border: 0;
		padding: 0;
		background: none;
		text-align: center;
		color: var(--fg);
		font-variant-numeric: tabular-nums;
	}
	.u {
		color: var(--muted);
		font-size: 0.8rem;
		margin-right: 2px;
	}
</style>
