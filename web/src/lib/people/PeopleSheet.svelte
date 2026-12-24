<script lang="ts">
	// The people list as a pop-up, for a bill or one of its items.
	import Button from '#lib/ui/Button.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import PeoplePicker from './PeoplePicker.svelte';

	let { title = 'Who shares it?', on, ontoggle, color, onclose }: { title?: string; on: string[]; ontoggle: (name: string) => void; color?: (name: string) => string; onclose: () => void } = $props();
	let list = $state<PeoplePicker>();
	function done() {
		list?.finish();
		onclose();
	}
</script>

<Sheet {title} sub={on.length ? `You and ${on.length} more` : 'Only you'} {onclose}>
	<PeoplePicker bind:this={list} {on} {ontoggle} {color} />
	{#snippet foot()}<Button kind="main" onclick={done}>Done</Button>{/snippet}
</Sheet>
