<script lang="ts">
	// A day in a form: "29-Dec" or "29-12-26" typed, or picked in the calendar. It holds the stored form, 2026-12-29.
	import { untrack } from 'svelte';
	import { day, readDay } from '#lib/format.ts';
	import PickDay from './PickDay.svelte';
	let { value = $bindable(''), label, required = false, autofocus = false, onkeydown }: { value?: string; label: string; required?: boolean; autofocus?: boolean; onkeydown?: (e: KeyboardEvent) => void } = $props();
	const say = (v: string) => (v ? day(v) : '');
	let text = $state(untrack(() => say(value)));
	let el = $state<HTMLInputElement>();
	// A day set from outside shows; what is being typed stays.
	$effect(() => {
		const v = value;
		untrack(() => { if (readDay(text) !== v) text = say(v); });
	});
	const wrong = $derived(text.trim() !== '' && !readDay(text));
	$effect(() => el?.setCustomValidity(wrong ? 'Type a day, like 29-12-26 or 29-Dec' : ''));
	function typed() {
		const d = readDay(text);
		if (d || !text.trim()) value = d;
	}
</script>

<span class="day">
	<!-- svelte-ignore a11y_autofocus -->
	<input bind:this={el} bind:value={text} aria-label={label} aria-invalid={wrong} placeholder="dd-mm-yy" autocomplete="off" {required} {autofocus} oninput={typed} onblur={() => { if (!wrong) text = say(value); }} {onkeydown} />
	<PickDay {value} label={label.toLowerCase()} onpick={(d) => { value = d; text = say(d); }} />
</span>

<style>
	.day { display: flex; align-items: center; gap: 4px; min-width: 0; }
	.day > input { flex: 1; min-width: 0; width: 100%; }
	.day > input[aria-invalid='true'] { border-color: var(--debit); }
</style>
