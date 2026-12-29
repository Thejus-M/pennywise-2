<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	// Settings → App: install the site as an app, and what is saved on this device.
	import { install, wayFor } from '#lib/install.svelte.ts';
	import { api } from '#lib/api.ts';
	import * as device from '#lib/device.ts';
	import { store } from '#lib/store.svelte.ts';
	import { ago } from '#lib/insights.ts';

	import Switch from '#lib/ui/Switch.svelte';
	import { canRead, dropModels, getModels, SIZE_MB, whyNot } from '#lib/read/here.ts';

	import { looks } from '#lib/read/looks.svelte.ts';
	import { tryHere } from '#lib/read/try.ts';
	import { factsOf } from '#lib/receipts/first-look.ts';

	const reads = $derived(looks.on);
	let part = $state(-1);
	let why = $state('');
	void looks.check();
	/** The made-up bill: is it read right on this device? */
	let trying = $state(false);
	let tried = $state<{ ok: boolean; text: string } | null>(null);
	async function tryIt() {
		if (trying) return;
		[trying, tried] = [true, null];
		try {
			const { ok, seconds, first } = await tryHere();
			const got = [first.shop, factsOf(first)].filter(Boolean).join(' · ');
			tried = { ok, text: ok ? `It works: ${got}. It took ${seconds.toFixed(1)} s.` : `This device read it wrong${got ? `: ${got}` : ''}. Use the server's reading.` };
		} catch (e) {
			tried = { ok: false, text: (e as Error).message };
		} finally {
			trying = false;
		}
	}
	async function readBills(on: boolean) {
		if (part >= 0) return;
		[why, tried] = ['', null];
		if (!on) return void (await dropModels(), await looks.check());
		part = 0;
		try {
			await getModels((p) => (part = p));
			if (!(await looks.check())) why = 'The browser did not keep the download. This device may be full.';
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
<section class="card wide" id="read-here">
	{#if canRead()}
		<Switch label="Read bills on this device" checked={reads || part >= 0} disabled={store.offline && !reads} onchange={(v) => void readBills(v)}
			hint="Each new photo gets a first look here at once: the shop, the day, the total and the payment that fits. The server's full reading takes its place. PDFs with text need no download." />
		{#if part >= 0}<p role="status">Downloading… {Math.round(part * 100)}%</p>
		{:else if why}<p class="bad" role="alert">{why}</p>
		{:else if !reads}<p>One download of {SIZE_MB} MB.</p>
		{:else}
			<div class="try">
				<p role="status" class:bad={tried && !tried.ok}>{trying ? 'Reading a made-up bill…' : (tried?.text ?? 'Ready. Try it with a made-up bill.')}</p>
				<Button busy={trying} onclick={() => void tryIt()}>{tried ? 'Try it again' : 'Try it'}</Button>
			</div>
		{/if}
	{:else}
		<h3>Read bills on this device</h3>
		<p>{whyNot()}{#if way === 'safe' && safeOrigin}&nbsp;Open <a href={safeOrigin}>{safeOrigin.replace('https://', '')}</a> instead.{/if}</p>
	{/if}
</section>

<style>

	.bad { color: var(--debit); }
	.card { justify-items: start; }
	.wide { justify-items: stretch; }
	.try { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 8px 16px; }
	.try p { flex: 1 1 200px; }
	p { margin: 0; font-size: 14px; line-height: 1.5; color: var(--dim-1); overflow-wrap: anywhere; }
	a { color: var(--accent-text); }
</style>
