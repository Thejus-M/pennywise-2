<script lang="ts">
	// Settings → App: install the site as an app, and what is saved on this device.
	import { install, wayFor } from '#lib/install.svelte.ts';
	import * as device from '#lib/device.ts';
	import { store } from '#lib/store.svelte.ts';
	import { ago } from '#lib/insights.ts';

	let { safeOrigin = null }: { safeOrigin?: string | null } = $props();
	const way = wayFor(navigator.userAgent, window.isSecureContext, navigator.maxTouchPoints > 1);
	let photos = $state(0);
	$effect(() => {
		store.cachedAt;
		device.photos().then((p) => (photos = p.length));
	});
</script>

<section class="card stagger-in" id="app" style="--i: 0">
	<h2>App on this device</h2>
	{#if install.inApp}
		<p class="cap">You use the installed app.</p>
	{:else if install.done}
		<p class="cap">Installed. Open pennywise from your apps.</p>
	{:else if install.ready}
		<p class="cap">Pennywise gets its own window and icon.</p>
		<button class="btn go" onclick={() => install.ask()}>Install pennywise</button>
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
	<h3 class="sub-h">Saved for offline use</h3>
	{#if device.ready()}
		<p class="cap">{store.cachedAt ? `Your payments, saved ${ago(store.cachedAt, store.now)}` : 'Nothing yet'}{photos ? `, and ${photos} ${photos === 1 ? 'photo' : 'photos'}` : ''}. All of it is encrypted. After a log out, only your password opens it, also when the server is off.</p>
	{:else if way === 'safe'}
		<p class="cap">Nothing. The browser can only encrypt at a safe address.</p>
	{:else}
		<p class="cap">Nothing. Log out and log in once to start.</p>
	{/if}
</section>

<style>
	.card { padding: 16px; border-radius: var(--r-lg); background: var(--surface); border: 1px solid var(--hairline); display: grid; gap: 10px; justify-items: start; scroll-margin-top: 16px; }
	h2 { margin: 0; font-size: 15px; font-weight: 700; }
	h3 { margin: 6px 0 0; font-size: 13px; font-weight: 650; color: var(--dim-1); }
	p { margin: 0; font-size: 13px; line-height: 1.5; color: var(--dim-1); overflow-wrap: anywhere; }
	a { color: var(--accent-text); }
	.go { min-height: 44px; padding: 0 18px; border-radius: var(--r-md); background: var(--accent); color: var(--on-accent); font-size: 14px; font-weight: 700; }
</style>
