<script lang="ts">
	// One labelled value of a ticket or a slip, tapped to correct it. A value that
	// was not read shows only where it can be typed.
	import InlineEdit from '#lib/ui/InlineEdit.svelte';

	let {
		label,
		value,
		text,
		kind = 'text',
		editable = false,
		mono = false,
		onsave
	}: {
		label: string;
		value: string | number | null | undefined;
		text?: string;
		kind?: 'text' | 'number' | 'date' | 'time';
		editable?: boolean;
		mono?: boolean;
		onsave: (v: string | number | null) => void;
	} = $props();
	const has = $derived(value !== null && value !== undefined && value !== '');
</script>

{#if has || editable}
	<div class="fact">
		<dt>{label}</dt>
		<dd class:num={mono}><InlineEdit {value} text={has ? (text ?? String(value)) : ''} {label} {kind} {editable} empty="Add" allowEmpty {onsave} /></dd>
	</div>
{/if}

<style>
	.fact { min-width: 0; display: grid; gap: 1px; align-content: start; justify-items: start; }
	dt { font-size: 12px; color: var(--dim-2); }
	dd { margin: 0; min-width: 0; max-width: 100%; font-size: 14.5px; font-weight: 650; overflow-wrap: anywhere; }
</style>
