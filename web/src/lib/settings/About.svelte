<script lang="ts">
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import { api } from '#lib/api.ts';
	import { store } from '#lib/store.svelte.ts';
	import { settings } from './state.svelte.ts';
	import { setDeveloper } from './developer.ts';
	import { tune } from './tune.svelte.ts';

	let about = $state<any>(null);
	onMount(tune.load);
	const home = $derived(tune.value('ai_home') !== false && !!tune.value('home_url'));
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
		<li><b>Receipt reader.</b> A model on this PC{home ? ', or on your home server,' : ''} reads the photos. They go nowhere else.</li>
		<li><b>Film posters.</b> {tune.value('poster_auto') === false ? 'Only when you ask for one, the' : 'The'} name of the film goes to Wikipedia, or to your own media server.</li>
		<li><b>Vehicle pictures.</b> When you press the button on a vehicle, its make, model and colour go to Wikipedia. The number plate stays here.</li>
		{#if store.developer && store.modules.cashew}<li><b>Cashew sync (developer).</b> Opens the Cashew web app (cashewapp.web.app) in your browser, with the rows to add in the link.</li>{/if}
		<li><b>Pennywise itself.</b> No telemetry, no update checks, no ads, no outside fonts. Your phone talks only to this PC.</li>
		{#if settings.cal?.enabled}<li><b>Calendar.</b> Your calendar app gets due dates from this PC{settings.cal.amounts ? ', with amounts' : ', without amounts'}.</li>{/if}
	</ul>
	<h3>Version</h3>
	<button class="version hit" onclick={tap}>pennywise {about?.version ?? ''}{about?.schema ? ` · schema v${about.schema}` : ''}</button>
	{#if about?.dataFolder}<p class="help">Data folder: <code>{about.dataFolder}</code></p>{/if}
</section>
{#if tune.all?.fixed.length}
	<section class="card" id="fixed">
		<details>
			<summary>Fixed limits</summary>
			<p class="help">These values can change only with a new version.</p>
			<dl>{#each tune.all.fixed as f (f.name)}<div><dt>{f.name}</dt><dd>{f.value}</dd></div>{/each}</dl>
		</details>
	</section>
{/if}

<style>
	summary { min-height: 32px; font-size: 14px; font-weight: 700; line-height: 32px; cursor: pointer; }
	dl { margin: 0; display: grid; }
	dl div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 2px 16px; padding: 9px 0; font-size: 14px; }
	dl div + div { border-top: 1px solid var(--sep); }
	dt { color: var(--dim-1); }
	dd { margin: 0; font-weight: 600; }
	.version { justify-self: start; min-height: 44px; font-size: 14px; color: var(--dim-1); user-select: none; -webkit-user-select: none; }
	code { font-family: var(--mono); overflow-wrap: anywhere; }
</style>
