<script lang="ts">
	// An amount whose digits roll to the new value (number odometer). The text
	// matches M.formatGrouped: Indian grouping, paise only when there are paise.
	// Under reduced motion the figure just changes.
	import NumberFlow from '@number-flow/svelte';
	import { M } from '#lib/store.svelte.ts';
	import { reduced } from '#lib/motion.ts';

	let {
		value,
		currency = 'INR',
		signed = false,
		round = false
	}: { value: number; currency?: string; signed?: boolean; round?: boolean } = $props();

	const v = $derived(round ? Math.round(value) : Math.round(Number(value) * 100) / 100);
	const paise = $derived(!round && Math.abs(v * 100 - Math.round(v) * 100) > 0.5);
	const sign = $derived(signed ? (v < 0 ? '-' : v > 0 ? '+' : '') : '');
	const prefix = $derived(sign + M.currencySymbol(currency || 'INR'));
</script>

<NumberFlow
	value={Math.abs(v)}
	{prefix}
	locales="en-IN"
	format={{ minimumFractionDigits: paise ? 2 : 0, maximumFractionDigits: paise ? 2 : 0 }}
	animated={!reduced()}
	trend={0}
/>
