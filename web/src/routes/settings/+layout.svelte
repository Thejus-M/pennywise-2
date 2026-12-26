<script lang="ts">
	// Settings: a list of sections and one page for each. A phone shows one at a time, a PC both.
	import { onMount, tick } from 'svelte';
	import { afterNavigate } from '$app/navigation';
	import { page } from '$app/state';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Way from '#lib/ui/Way.svelte';
	import SettingsNav from '#lib/settings/SettingsNav.svelte';
	import { SECTIONS } from '#lib/settings/index.ts';
	import { settings } from '#lib/settings/state.svelte.ts';
	import { tune } from '#lib/settings/tune.svelte.ts';
	import { store } from '#lib/store.svelte.ts';
	import { api } from '#lib/api.ts';
	import { getPref } from '#lib/prefs.ts';
	import * as device from '#lib/device.ts';

	let { children } = $props();
	const id = $derived(page.params.section ?? (store.wide ? 'look' : ''));
	const section = $derived(SECTIONS.find((s) => s.id === id));

	onMount(() => {
		settings.theme = getPref('theme');
		settings.load();
		store.loadBanks();
	});

	// A result of the search: its row comes into view and shows itself for a moment.
	afterNavigate(async (nav) => {
		const at = nav.to?.url.hash.slice(1);
		if (!at) return;
		await tick();
		let el = document.getElementById(tune.rowOf(at));
		// The section may still load its data.
		for (let i = 0; !el && i < 12; i++) {
			await new Promise((ok) => setTimeout(ok, 150));
			el = document.getElementById(tune.rowOf(at));
		}
		if (!el) return;
		const fold = el.closest('details') ?? el.querySelector('details');
		if (fold) fold.open = true;
		el.scrollIntoView({ block: 'center' });
		el.classList.add('found');
		setTimeout(() => el.classList.remove('found'), 1600);
	});

	async function logout() {
		// The device locks at once: a server that hangs, or a closed tab, must not leave it open.
		const told = api.post('/logout').catch(() => null);
		await device.lock();
		await told;
		location.href = '/';
	}
</script>

<main class="pw-page page" class:wide={store.wide}>
	{#if store.wide}
		<PageHeader title="Settings" way={false} />
		<div class="two">
			<div class="nav"><SettingsNav current={section?.under ?? id} onlogout={logout} /></div>
			<div class="part">
				{#if section}<div><Way /><h2>{section.name}</h2></div>{/if}
				{@render children()}
			</div>
		</div>
	{:else if page.params.section}
		<PageHeader title={section?.name ?? 'Settings'} back="/settings" backLabel="Back to Settings" />
		<div class="part">{@render children()}</div>
	{:else}
		<PageHeader title="Settings" />
		<SettingsNav onlogout={logout} />
	{/if}
</main>

<style>
	.two { display: grid; grid-template-columns: 264px minmax(0, 720px); gap: 32px; align-items: start; }
	@media (max-width: 1099px) { .two { grid-template-columns: 200px minmax(0, 1fr); gap: 20px; } }
	.nav { position: sticky; top: 16px; max-height: calc(100dvh - 32px); overflow-y: auto; scrollbar-width: thin; }
	h2 { margin: 0; font-size: var(--t-lg); font-weight: 700; }
	.part { display: grid; gap: 16px; min-width: 0; }
	/* The parts of a section share these; each one only adds what is its own. */
	.part :global(section.card) { display: grid; gap: 12px; padding: 16px; }
	.part :global(h3) { margin: 4px 0 0; font-size: 14px; font-weight: 700; }
	.part :global(.help) { margin: 0; font-size: 13px; line-height: 1.5; color: var(--dim-2); }
	.part :global(section ul:not([class])) { margin: 0; padding-left: 18px; display: grid; gap: 8px; font-size: 14px; line-height: 1.5; color: var(--dim-1); }
	.part :global(.buttons) { display: flex; flex-wrap: wrap; gap: 8px; }
	.part :global(input:not([type='checkbox'], [type='radio'])),
	.part :global(select) { width: 100%; min-width: 0; min-height: 44px; padding: 0 12px; border: 1px solid var(--border-normal); border-radius: var(--r-md); background: var(--raised); color: var(--fg); font: inherit; font-size: 16px; }
	.part :global(input[type='checkbox']) { flex: none; width: 20px; height: 20px; accent-color: var(--accent); }
	.part :global(input::placeholder) { color: var(--dim-4); }
	.part :global(.field) { display: grid; gap: 4px; font-size: 13px; font-weight: 600; color: var(--dim-1); }
	.part :global(.found) { border-radius: var(--r-md); animation: found 1.6s var(--ease-out); }
	@keyframes -global-found { 0%, 60% { background: var(--accent-container); box-shadow: 0 0 0 8px var(--accent-container); } }
</style>
