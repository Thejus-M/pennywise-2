<script lang="ts">
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import { api } from '#lib/api.ts';
	import { store } from '#lib/store.svelte.ts';
	import { setDeveloper } from './developer.ts';
	import { tune } from './tune.svelte.ts';

	let about = $state<any>(null);
	onMount(tune.load);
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
	<p class="help"><a href="/settings/internet">What leaves this PC</a> has a page of its own.</p>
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
