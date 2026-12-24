<script lang="ts">
	// One setting: its name, one line of help, and the control at the right (under it when there is no room).
	import type { Snippet } from 'svelte';
	let { name, help = '', id = undefined, children }: { name: string; help?: string; /** The search jumps to it. */ id?: string; children: Snippet } = $props();
</script>

<div class="row" {id}>
	<div class="txt">
		<span class="name">{name}</span>
		{#if help}<span class="help">{help}</span>{/if}
	</div>
	<div class="ctl">{@render children()}</div>
</div>

<style>
	.row { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 16px; min-height: 52px; padding: 8px 0; }
	.txt { flex: 1 1 200px; min-width: 0; display: grid; gap: 2px; }
	.name { font-size: 14px; font-weight: 600; }
	.help { font-size: 13px; line-height: 1.45; color: var(--dim-2); }
	.ctl { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; max-width: 100%; }
</style>
