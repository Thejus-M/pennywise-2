<script lang="ts">
	// One box for each digit of a code. The boxes share the width, so eight fit on a small phone.
	// Typing moves on, Backspace goes back, a paste (also a whole SMS) fills all. Full: it sends.
	import { onMount, tick } from 'svelte';
	import { codeFrom } from '#lib/shell/ask.ts';

	let { length, onfull, disabled = false, bad = false, label, value = '', onchange }: { /** What was typed before. */ value?: string; onchange?: (typed: string) => void; length: number; onfull: (code: string) => void; disabled?: boolean; bad?: boolean; label: string } = $props();
	// svelte-ignore state_referenced_locally
	let digits = $state<string[]>(Array.from({ length }, (_, i) => value[i] ?? ''));
	// Digits typed since the last send. A full set sends by itself once; typing over it waits until
	// every digit is new (or Enter), so a half-changed code never reaches the bank.
	// svelte-ignore state_referenced_locally
	let typed = new Set<number>(digits.flatMap((d, i) => (d ? [i] : [])));
	let boxes: HTMLInputElement[] = $state([]);
	onMount(() => void tick().then(() => boxes[Math.max(0, digits.findIndex((d) => !d))]?.focus()));
	// The whole start: a digit with an empty box before it does not keep its place.
	$effect(() => onchange?.(digits.slice(0, digits.indexOf('') < 0 ? length : digits.indexOf('')).join('')));

	function fill(text: string, from = 0) {
		const code = text.length > 1 ? codeFrom(text, length) : text.replace(/\D/g, '');
		if (!code) return;
		const at = code.length > 1 ? 0 : from;
		digits = digits.map((d, i) => (i >= at && i < at + code.length ? code[i - at] : code.length > 1 ? '' : d));
		for (let i = at; i < Math.min(length, at + code.length); i++) typed.add(i);
		boxes[Math.min(at + code.length, length - 1)]?.focus();
		if (typed.size === length) done();
	}
	function done() {
		if (!digits.every(Boolean) || disabled) return;
		typed.clear();
		onfull(digits.join(''));
	}
	function input(i: number, el: HTMLInputElement) {
		const v = el.value.replace(/\D/g, '');
		if (!v) digits[i] = '';
		else if (v.length === 2 && digits[i]) fill(v.replace(digits[i], '') || v[1], i); // typed over a full box
		else fill(v, i);
		el.value = digits[i];
	}
	function key(i: number, e: KeyboardEvent) {
		if (e.key === 'Backspace' && !digits[i] && i > 0) {
			e.preventDefault();
			digits[i - 1] = '';
			boxes[i - 1]?.focus();
		} else if (e.key === 'ArrowLeft') boxes[i - 1]?.focus();
		else if (e.key === 'ArrowRight') boxes[i + 1]?.focus();
		else if (e.key === 'Enter') done();
	}
</script>

<div class="boxes" class:bad role="group" aria-label={label}>
	{#each digits as d, i (i)}
		<input
			bind:this={boxes[i]}
			value={d}
			inputmode="numeric"
			autocomplete={i === 0 ? 'one-time-code' : 'off'}
			aria-label="Digit {i + 1} of {length}"
			aria-invalid={bad || undefined}
			{disabled}
			oninput={(e) => input(i, e.currentTarget)}
			onkeydown={(e) => key(i, e)}
			onfocus={(e) => e.currentTarget.select()}
			onpaste={(e) => {
				e.preventDefault();
				fill(e.clipboardData?.getData('text') ?? '');
			}}
		/>
	{/each}
</div>

<style>
	.boxes { display: flex; gap: 6px; justify-content: center; }
	input {
		flex: 1;
		min-width: 0;
		max-width: 46px;
		height: 54px;
		padding: 0;
		text-align: center;
		font-family: var(--mono);
		font-size: 22px;
		font-weight: 700;
		color: var(--fg);
		border-radius: var(--r-md);
		background: var(--surface);
		border: 1px solid var(--border-normal);
	}
	input:focus { outline: 2px solid var(--focus); outline-offset: 0; border-color: transparent; }
	.bad input { border-color: var(--debit); }
	input:disabled { opacity: 0.6; }
</style>
