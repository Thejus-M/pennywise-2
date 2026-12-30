<script lang="ts">
	// A button that must not go off by a slip: hold it. A bar grows from its middle to its edges, and at the
	// edges it is done. A short tap says what will happen. For something that Undo can bring back, do not ask at all.
	import type { Snippet } from 'svelte';
	import { holdConfirm } from '#lib/motion.ts';

	let { text, onyes, when = true, children }: {
		/** What happens: shown after a short tap. */
		text: string;
		onyes: () => void;
		/** Only now does it need to be sure; else the button works as always. */
		when?: boolean;
		/** The button. */
		children: Snippet;
	} = $props();
	let says = $state(false);
	let root = $state<HTMLElement>();
	$effect(() => {
		const b = when ? root?.querySelector<HTMLElement>('button') : null;
		if (!b) return void (says = false);
		const hold = holdConfirm(b, { onConfirm: () => ((says = false), onyes()), onShort: () => (says = true) });
		return () => hold.destroy();
	});
</script>

<span class="ask" class:says bind:this={root}>
	{@render children()}
	{#if says}<span class="t" role="status">{text} <b>Hold the button.</b></span>{/if}
</span>

<style>
	.ask { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 6px 12px; min-width: 0; }
	.ask.says { flex: 1 1 100%; }
	.t { flex: 1 1 220px; min-width: 0; font-size: 13px; line-height: 1.45; color: var(--dim-1); white-space: normal; text-align: left; }
</style>
