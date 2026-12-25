<script lang="ts">
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import { api } from '#lib/api.ts';
	import { store } from '#lib/store.svelte.ts';
	import { settings } from './state.svelte.ts';
	import { setDeveloper } from './developer.ts';

	let about = $state<any>(null);
	onMount(async () => (about = await api.get('/about').catch(() => null)));

	// Seven taps on the version turn the developer switch on.
	let taps = 0;
	let timer: ReturnType<typeof setTimeout>;
	async function tap() {
		clearTimeout(timer);
		timer = setTimeout(() => (taps = 0), 5000);
		taps++;
		if (store.developer) {
			if (taps >= 4) store.toast('Developer mode is already on');
		} else if (taps === 7) {
			taps = 0;
			if (await setDeveloper(true)) store.toast('Developer mode on', 'credit');
		} else if (taps >= 4) store.toast(`${7 - taps} more tap${7 - taps === 1 ? '' : 's'}…`);
	}
</script>

<section class="card">
	<h3>What leaves this PC</h3>
	<ul>
		<li><b>Bank fetchers.</b> When you press Fetch, the fetcher opens your bank's own website ({store.banks.filter((b: any) => b.configured).map((b: any) => b.label).join(', ') || 'none set up'}) in a browser on this PC. Nothing else is sent to the bank.</li>
		<li><b>Receipt reader.</b> Reads photos with a model on this PC (127.0.0.1). The photos stay here.</li>
		{#if store.developer && store.modules.cashew}<li><b>Cashew sync (developer).</b> Opens the Cashew web app (cashewapp.web.app) in your browser, with the rows to add in the link.</li>{/if}
		<li><b>Pennywise itself.</b> No telemetry, no update checks, no ads, no outside fonts. Your phone talks only to this PC.</li>
		{#if settings.cal?.enabled}<li><b>Calendar.</b> Your calendar app gets due dates from this PC{settings.cal.amounts ? ', with amounts' : ', without amounts'}.</li>{/if}
	</ul>
	<h3>Version</h3>
	<button class="version hit" onclick={tap}>pennywise {about?.version ?? ''}{about?.schema ? ` · schema v${about.schema}` : ''}</button>
	<p class="help">Something is wrong with a fetch? <a href="/settings/records">Fetch records</a> show what it did.</p>
	{#if about?.dataFolder}<p class="help">Data folder: <code>{about.dataFolder}</code></p>{/if}
</section>

<style>
	.version { justify-self: start; min-height: 44px; font-size: 14px; color: var(--dim-1); user-select: none; -webkit-user-select: none; }
	code { font-family: var(--mono); overflow-wrap: anywhere; }
</style>
