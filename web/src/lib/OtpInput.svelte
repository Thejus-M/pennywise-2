<!-- OTP boxes (DESIGN.md §6). One real input sits over the boxes, so SMS
     autofill (one-time-code), paste and the number keypad all work. -->
<script lang="ts">
	let {
		value = $bindable(''),
		digits = 6,
		label,
		onfull
	}: { value?: string; digits?: number; label: string; onfull?: (v: string) => void } = $props();

	let focused = $state(false);
	let input = $state<HTMLInputElement>();

	function oninput() {
		value = value.replace(/\D/g, '').slice(0, digits);
		if (value.length === digits) onfull?.(value);
	}

	$effect(() => {
		input?.focus();
	});
</script>

<div class="otp" style:--n={digits}>
	{#each Array.from({ length: digits }, (_, i) => i) as i (i)}
		<span class="box" class:on={focused && i === Math.min(value.length, digits - 1)} class:filled={i < value.length}
			>{value[i] ?? ''}</span
		>
	{/each}
	<input
		bind:this={input}
		bind:value
		{oninput}
		onfocus={() => (focused = true)}
		onblur={() => (focused = false)}
		inputmode="numeric"
		autocomplete="one-time-code"
		pattern="[0-9]*"
		maxlength={digits}
		aria-label={label}
	/>
</div>

<style>
	.otp {
		position: relative;
		display: grid;
		grid-template-columns: repeat(var(--n), 1fr);
		gap: var(--s-2);
		max-width: 360px;
	}
	.box {
		display: grid;
		place-items: center;
		height: 56px;
		border-radius: var(--radius-sm);
		background: var(--surface);
		box-shadow: inset 0 0 0 1px var(--line);
		font-size: 24px;
		font-weight: 750;
		font-variant-numeric: tabular-nums;
		transition: box-shadow var(--t-fast) var(--ease-out);
	}
	.box.filled {
		box-shadow: inset 0 0 0 1px var(--muted);
	}
	.box.on {
		box-shadow: inset 0 0 0 2px var(--accent);
	}
	input {
		position: absolute;
		inset: 0;
		opacity: 0;
		min-height: 0;
		height: 100%;
		caret-color: transparent;
	}
</style>
