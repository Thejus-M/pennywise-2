<script lang="ts">
	// A vehicle at a glance: its picture, else the icon of its kind.
	import Icon from '#lib/ui/Icon.svelte';
	import { iconOf, photoOf, type Vehicle } from './vehicles.ts';

	let { v, size = 28 }: { v: Vehicle; size?: number } = $props();
	let broken = $state('');
	const src = $derived(photoOf(v));
</script>

<span class="mark" style="--s:{size}px" aria-hidden="true">
	{#if src && broken !== src}<img {src} alt="" loading="lazy" onerror={() => (broken = src)} />{:else}<Icon name={iconOf(v.kind)} size={Math.round(size * 0.6)} />{/if}
</span>

<style>
	.mark { flex: none; display: grid; place-items: center; width: var(--s); height: var(--s); overflow: hidden; border-radius: calc(var(--s) * 0.28); background: var(--chip); color: var(--dim-1); }
	img { width: 100%; height: 100%; object-fit: cover; }
</style>
