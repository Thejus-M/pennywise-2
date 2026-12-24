<script lang="ts">
	// A question in the place of the button that needs it: no pop-up of the browser. The safe answer has
	// the focus; Esc is "No". For something that Undo can bring back, do not ask at all.
	import type { Snippet } from 'svelte';
	import Button from './Button.svelte';

	let { text, yes = 'Yes', no = 'Cancel', danger = false, onyes, children }: {
		text: string;
		/** Says what happens: "Unlock", not "Yes". */
		yes?: string;
		no?: string;
		danger?: boolean;
		onyes: () => void;
		/** The button that asks; it calls `ask`. */
		children: Snippet<[() => void]>;
	} = $props();
	let open = $state(false);
	let root = $state<HTMLElement>();

	function shut() {
		open = false;
		// The button is back in its place: the focus goes back to it.
		requestAnimationFrame(() => root?.querySelector<HTMLElement>('button, a')?.focus());
	}
	function keys(e: KeyboardEvent) {
		if (!open || e.key !== 'Escape') return;
		e.preventDefault();
		e.stopPropagation();
		shut();
	}
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<span class="ask" class:open bind:this={root} onkeydown={keys}>
	{#if open}
		<span class="q" role="group" aria-label={text}>
			<span class="t">{text}</span>
			<span class="two"><Button small first kind="quiet" onclick={shut}>{no}</Button><Button small kind={danger ? 'danger' : 'tonal'} onclick={() => { shut(); onyes(); }}>{yes}</Button></span>
		</span>
	{:else}
		{@render children(() => (open = true))}
	{/if}
</span>

<style>
	.ask { display: inline-flex; min-width: 0; }
	.ask.open { flex: 1 1 100%; }
	.q { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 12px; min-width: 0; padding: 8px 12px; border-radius: var(--r-md); background: var(--raised); white-space: normal; text-align: left; }
	.t { flex: 1 1 220px; min-width: 0; font-size: 13px; font-weight: 500; line-height: 1.45; color: var(--fg); }
	.two { display: flex; gap: 6px; margin-left: auto; }
</style>
