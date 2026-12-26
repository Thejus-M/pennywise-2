<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	// Settings → App: install the site as an app, and what is saved on this device.
	import { install, wayFor } from '#lib/install.svelte.ts';
	import { api } from '#lib/api.ts';
	import * as device from '#lib/device.ts';
	import { store } from '#lib/store.svelte.ts';
	import { ago } from '#lib/insights.ts';

	import Switch from '#lib/ui/Switch.svelte';
	import { canRead, dropModels, getModels, hasModels, SIZE_MB } from '#lib/read/here.ts';

	let reads = $state(false);
	let part = $state(-1);
	let why = $state('');
	void hasModels().then((h) => (reads = h));
	async function readBills(on: boolean) {
		if (part >= 0) return;
		why = '';
		if (!on) return void (await dropModels(), (reads = false));
		part = 0;
		try {
			await getModels((p) => (part = p));
			reads = true;
		} catch (e) {
			why = (e as Error).message;
		} finally {
			part = -1;
		}
	}

	let safeOrigin = $state<string | null>(null);
	$effect(() => void api.get<any>('/about').then((a) => (safeOrigin = a.safeOrigin)).catch(() => null));
	const way = wayFor(navigator.userAgent, window.isSecureContext, navigator.maxTouchPoints > 1);
	let photos = $state(0);
	$effect(() => {
		store.cachedAt;
		device.photos().then((p) => (photos = p.length));
	});
</script>

<section class="card">
	<h3>App on this device</h3>
	{#if install.inApp}
		<p class="cap">You use the installed app.</p>
	{:else if install.done}
		<p class="cap">Installed. Open pennywise from your apps.</p>
	{:else if install.ready}
		<p class="cap">Pennywise gets its own window and icon.</p>
		<Button kind="main" onclick={() => install.ask()}>Install pennywise</Button>
	{:else if way === 'safe'}
		<p class="cap">This address ({location.host}) is not encrypted, so the browser cannot install the app or save data for offline use.
			{#if safeOrigin}Open <a href={safeOrigin}>{safeOrigin.replace('https://', '')}</a> on this device and install it there.{/if}</p>
	{:else if way === 'ios'}
		<p class="cap">In Safari, tap Share, then "Add to Home Screen".</p>
	{:else if way === 'firefox-phone'}
		<p class="cap">Open the Firefox menu ⋮ and tap "Add app to Home screen".</p>
	{:else if way === 'firefox'}
		<p class="cap">Firefox on a computer cannot install apps. Open this address in Brave, Chrome or Edge and install it there.</p>
	{:else}
		<p class="cap">Open the browser menu and choose "Install app" or "Install pennywise". If it says "Open in pennywise", it is installed already.</p>
	{/if}
</section>
<section class="card" id="saved">
	<h3>Saved for offline use</h3>
	{#if device.ready()}
		<p class="cap">{store.cachedAt ? `Your payments, saved ${ago(store.cachedAt, store.now)}` : 'Nothing yet'}{photos ? `, and ${photos} ${photos === 1 ? 'photo' : 'photos'}` : ''}. All of it is encrypted. After a log out, only your password opens it, also when the server is off.</p>
	{:else if way === 'safe'}
		<p class="cap">Nothing. The browser can only encrypt at a safe address.</p>
	{:else}
		<p class="cap">Nothing. Log out and log in once to start.</p>
	{/if}
</section>
{#if device.ready() && canRead()}
	<section class="card wide" id="read-here">
		<Switch label="Read bills on this device" checked={reads || part >= 0} disabled={store.offline && !reads} onchange={(v) => void readBills(v)}
			hint="With no server, a waiting photo shows its total and the payment that fits. The server reads it fully later. PDFs with text need no download." />
		{#if part >= 0}<p role="status">Downloading… {Math.round(part * 100)}%</p>
		{:else if why}<p class="bad">{why}</p>
		{:else if !reads}<p>One download of {SIZE_MB} MB.</p>{/if}
	</section>
{/if}

<style>

	.bad { color: var(--debit); }
	.card { justify-items: start; }
	.wide { justify-items: stretch; }
	p { margin: 0; font-size: 14px; line-height: 1.5; color: var(--dim-1); overflow-wrap: anywhere; }
	a { color: var(--accent-text); }
</style>
