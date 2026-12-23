<script lang="ts">
	// The product photo of one bill item (cut from the bill's photo), if there is one.
	import { store } from '#lib/store.svelte.ts';
	let { id, line, size = 36 }: { id: string; line: number; size?: number } = $props();
</script>

<img class="th" src={store.itemPhotoUrl(id, line)} alt="" width={size} height={size} loading="lazy" style="width:{size}px;height:{size}px" />

<style>
	.th {
		flex: none;
		object-fit: cover;
		border-radius: 8px;
		background: var(--sunken);
	}
</style>
