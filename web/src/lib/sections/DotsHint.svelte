<script lang="ts">
	// One time, under the first transfer in the list: what its dots are.
	import Button from '#lib/ui/Button.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import MatchHelp from '#lib/ui/MatchHelp.svelte';
	import { HINT_DOTS, seen } from '#lib/tips.ts';
	let { onclose }: { onclose: () => void } = $props();
	let open = $state(false);
	const done = () => {
		seen(HINT_DOTS);
		onclose();
	};
</script>

<aside class="hint" aria-label="About the dots">
	<span class="dots" aria-hidden="true"><i></i><i></i></span>
	<span>These dots say how sure the match is.</span>
	<Button small kind="quiet" onclick={() => (open = true)}>What they mean</Button>
	<IconBtn icon="close" label="Hide this hint" onclick={done} />
</aside>
{#if open}<MatchHelp onclose={done} />{/if}

<style>
	.hint { display: grid; grid-template-columns: auto minmax(0, 1fr) auto auto; align-items: center; gap: 8px; margin: 2px 0 6px; padding: 2px 2px 2px 14px; border-radius: var(--r-lg); background: var(--surface); font-size: 13px; color: var(--dim-1); }
	.dots { display: flex; gap: 3px; }
	i { width: 7px; height: 7px; border-radius: 50%; background: var(--accent-text); }
</style>
