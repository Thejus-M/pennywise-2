<script lang="ts">
	// The lines of "Photo info". The place goes to a map only when the user taps it.
	import Icon from '#lib/ui/Icon.svelte';
	import { noCameraData, photoFacts, type PhotoInfo } from './photo-info.ts';
	/** null: it is on its way; false: it did not load. */
	let { info }: { info: PhotoInfo | null | false } = $props();
	const facts = $derived(info ? photoFacts(info, new Date(), navigator.userAgent, navigator.maxTouchPoints > 1) : []);
</script>

{#if info}
	<dl>
		{#each facts as f (f.label)}
			<dt>{f.label}</dt>
			<dd>{f.value}{#if f.map}<a href={f.map} target={f.map.startsWith('https:') ? '_blank' : undefined} rel="noopener noreferrer"><Icon name="pin" size={15} /> Open in maps</a>{/if}</dd>
		{/each}
	</dl>
	{#if noCameraData(info)}<p>The photo holds no camera data.</p>{/if}
{:else}
	<p role="status">{info === false ? 'The photo info did not load. Open it again.' : 'Looking at the photo…'}</p>
{/if}

<style>
	dl { margin: 0; display: grid; grid-template-columns: auto minmax(0, 1fr); gap: 4px 18px; }
	dt, p { color: var(--dim-2); }
	dd { margin: 0; text-align: right; overflow-wrap: anywhere; font-variant-numeric: tabular-nums; }
	p { margin: 6px 0 0; }
	p:first-child { margin: 0; }
	a { display: flex; width: fit-content; align-items: center; gap: 5px; min-height: 44px; margin: -6px 0 -6px auto; color: var(--accent-text); font-weight: 600; }
</style>
