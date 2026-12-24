<script lang="ts">
	// The people list as a pop-up, for a bill or one of its items.
	import Button from '#lib/ui/Button.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import PeoplePicker from './PeoplePicker.svelte';

	let { title = 'Who shares it?', on, ontoggle, color, onclose }: { title?: string; on: string[]; ontoggle: (name: string) => void; color?: (name: string) => string; onclose: () => void } = $props();
</script>

<Sheet {title} sub={on.length ? `You and ${on.length} more` : 'Only you'} {onclose}>
	<PeoplePicker {on} {ontoggle} {color} />
	{#snippet foot()}<Button kind="main" onclick={onclose}>Done</Button>{/snippet}
</Sheet>
