<script lang="ts">
	// Categories on a page of their own: add, rename and delete them.
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import CategoryList from '#lib/categories/CategoryList.svelte';
	import { store } from '#lib/store.svelte.ts';
</script>

<svelte:head><title>Categories</title></svelte:head>
<main class="pw-page page" class:wide={store.wide}>
	<PageHeader title="Categories" back="/settings/pages" backLabel="Back to More pages" />
	<CategoryList />
</main>
