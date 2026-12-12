<!-- The Pennywise mark: the first app's "p" with its red balloon, in khata gold.
     `tile` draws the wine app-icon tile behind it (DESIGN.md §11). -->
<script lang="ts">
	let { size = 28, tile = false }: { size?: number; tile?: boolean } = $props();
</script>

<svg class="logo" width={size} height={size} viewBox="0 0 512 512" aria-hidden="true">
	{#if tile}<rect width="512" height="512" rx="112" fill="#5a1418" />{/if}
	<g transform="translate(34 53) scale(0.78)" fill="none" stroke-linecap="round">
		<path d="M150 150V440M150 270a110 110 0 1 0 220 0a110 110 0 1 0 -220 0" stroke="#f2b705" stroke-width="56" />
		<path d="M404 140q-16 22 -4 44" stroke="#e5484d" stroke-width="12" />
		<circle cx="404" cy="96" r="44" fill="#e5484d" />
	</g>
</svg>

<style>
	.logo {
		display: block;
		flex: none;
	}
</style>
