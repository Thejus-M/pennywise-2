<script lang="ts">
	// The device's own calendar behind a button. Its own field stays out of sight: it writes the day in the
	// order of the browser's language, and the app has one way to write a day.
	import Icon from './Icon.svelte';
	let { value = '', label, onpick }: { value?: string; label: string; onpick: (iso: string) => void } = $props();
	let el = $state<HTMLInputElement>();
	function open() {
		try {
			el?.showPicker();
		} catch {
			/* this browser has no calendar to show: the day can be typed */
		}
	}
</script>

<span class="pick">
	<input bind:this={el} type="date" {value} tabindex="-1" aria-hidden="true" onchange={(e) => e.currentTarget.value && onpick(e.currentTarget.value)} />
	<!-- The field beside it keeps the focus, so it is not saved and closed by this tap. -->
	<button type="button" aria-label="Pick {label} in a calendar" title="Calendar" onpointerdown={(e) => e.preventDefault()} onclick={open}><Icon name="calendar" size={16} /></button>
</span>

<style>
	.pick { position: relative; display: inline-grid; flex: none; }
	input { position: absolute; inset: 0; width: 100%; height: 100%; min-height: 0; margin: 0; padding: 0; border: 0; opacity: 0; pointer-events: none; }
	button { position: relative; display: grid; place-items: center; width: 36px; height: 36px; border-radius: var(--r-sm); color: var(--dim-1); }
	@media (pointer: coarse) { button { width: 44px; height: 44px; } }
	@media (hover: hover) { button:hover { background: var(--fill-hover); color: var(--fg); } }
</style>
