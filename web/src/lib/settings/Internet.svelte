<script lang="ts">
	// The modules that ask the internet: each one is off until the user says yes, and can go off again. Under
	// them, everything else that leaves this PC. The server gives no module a way out while it is off.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import { store } from '#lib/store.svelte.ts';
	import { settings } from './state.svelte.ts';
	import SettingRow from './SettingRow.svelte';
	import { tune } from './tune.svelte.ts';

	onMount(tune.load);
	const home = $derived(tune.value('ai_home') !== false && !!tune.value('home_url'));
	const rows = $derived((tune.all?.settings ?? []).filter((s) => s.page === 'internet' && (s.key !== 'poster_auto' || tune.value('net_films') === true)));
</script>

<section class="card">
	<h3>Modules</h3>
	<p class="help">Each module is off until you turn it on. While it is off, the server sends nothing for it.</p>
	{#if tune.failed}
		<EmptyState error title="The modules did not load"><Button onclick={tune.load}>Try again</Button></EmptyState>
	{:else if !tune.all}
		<Skeleton rows={2} />
	{:else}
		{#each rows as s (s.key)}
			<SettingRow id={s.key} name={s.name} help={s.help}>
				<Switch bare checked={s.value === true} label={s.name} disabled={store.offline || tune.saving === s.key} onchange={(on: boolean) => tune.put(s, on)} />
			</SettingRow>
		{/each}
	{/if}
</section>
<section class="card" id="leaves">
	<h3>What else leaves this PC</h3>
	<ul>
		<li><b>Bank fetches.</b> Only when you press Fetch. A browser on this PC opens the website of your own bank{store.banks.some((b: any) => b.configured) ? ` (${store.banks.filter((b: any) => b.configured).map((b: any) => b.label).join(', ')})` : ''}.</li>
		{#if home}<li><b>Your home server.</b> It reads bill photos and suggests categories. It is in your own network. <a href="/settings/ai#ai_home">Change it</a></li>{/if}
		{#if store.developer && store.modules.cashew}<li><b>Cashew sync (developer).</b> Opens the Cashew web app (cashewapp.web.app) in your browser, with the rows to add in the link.</li>{/if}
		{#if settings.cal?.enabled}<li><b>Calendar.</b> Your calendar app gets due dates from this PC{settings.cal.amounts ? ', with amounts' : ', without amounts'}.</li>{/if}
	</ul>
	<p class="help">Everything else stays here: payments, bills, photos, notes and people. No telemetry, no update checks, no ads. Your phone talks only to this PC.</p>
</section>

<style>
	ul { margin: 0; padding-left: 18px; display: grid; gap: 8px; font-size: 14px; }
	p { margin: 0; }
</style>
