<script lang="ts">
	// An amount whose digits roll to the new value (number odometer). The text
	// matches M.formatGrouped: Indian grouping, always with paise.
	// Under reduced motion the figure just changes.
	import NumberFlow from '@number-flow/svelte';
	import { M } from '#lib/store.svelte.ts';
	import { reduced } from '#lib/motion.ts';

	let {
		value,
		currency = 'INR',
		signed = false
	}: { value: number; currency?: string; signed?: boolean } = $props();

	const v = $derived(Math.round(Number(value) * 100) / 100);
	const sign = $derived(signed ? (v < 0 ? '-' : v > 0 ? '+' : '') : '');
	const prefix = $derived(sign + M.currencySymbol(currency || 'INR'));
</script>

<NumberFlow
	value={Math.abs(v)}
	{prefix}
	locales="en-IN"
	format={{ minimumFractionDigits: 2, maximumFractionDigits: 2 }}
	animated={!reduced()}
	trend={0}
/>
