<script lang="ts">
	import '#lib/tokens.css';
	import { onMount } from 'svelte';
	import { version } from '$app/env';
	import { afterNavigate } from '$app/navigation';
	import { reduced } from '#lib/motion.ts';
	import { store } from '#lib/store.svelte.ts';
	import { api, setUnauthorizedHandler } from '#lib/api.ts';
	import { applyPrefs, toggleAmounts } from '#lib/prefs.ts';
	import Toasts from '#lib/ui/Toasts.svelte';
	import Login from '#lib/sections/Login.svelte';
	import Rail from '#lib/shell/Rail.svelte';
	import Activity from '#lib/shell/Activity.svelte';
	import LoginDialog from '#lib/shell/LoginDialog.svelte';
	import CommandPalette from '#lib/shell/CommandPalette.svelte';
	import TabBar from '#lib/shell/TabBar.svelte';
	import KeyHelp from '#lib/shell/KeyHelp.svelte';
	import AiCard from '#lib/shell/AiCard.svelte';
	import BillViewer from '#lib/receipts/BillViewer.svelte';

	let { children } = $props();
	let auth = $state<'checking' | 'in' | 'out'>('checking');

	function start() {
		auth = 'in';
		store.init();
	}

	// Pose to pose: the new page eases in once it is drawn. No view transition: that froze the old page
	// until the new one (a long list) was built, so a switch felt stuck. The animation runs on the
	// compositor, so it costs nothing while the page renders.
	let contentEl = $state<HTMLElement>();
	// Same route and same params: only the query changed (a filter), so no fade.
	const samePage = (nav: { from: { route: { id: string | null }; params: Record<string, string> | null } | null; to: { route: { id: string | null }; params: Record<string, string> | null } | null }) =>
		!!nav.from && !!nav.to && nav.from.route.id === nav.to.route.id && JSON.stringify(nav.from.params) === JSON.stringify(nav.to.params);
	afterNavigate((nav) => {
		if (nav.from) store.navigated = true;
		if (nav.type === 'enter' || !contentEl || reduced() || samePage(nav)) return;
		// opacity only: a transform here would move every fixed bar and sheet inside the page while it runs
		contentEl.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 220, easing: 'cubic-bezier(0.16, 1, 0.3, 1)' });
	});

	// The loading page (app.html) fades out once there is something to show: the login, or the first data.
	$effect(() => {
		if (auth === 'checking' || (auth === 'in' && store.loading && !store.snap)) return;
		const el = document.getElementById('splash');
		if (!el) return;
		// let the logo finish its one play (the p draws, the balloon lifts: about 1.1 s from page start),
		// even when the data is ready sooner
		const wait = reduced() || el.classList.contains('quiet') ? 0 : Math.max(0, 1150 - performance.now());
		setTimeout(() => {
			el.classList.add('gone');
			setTimeout(() => el.remove(), 400);
		}, wait);
	});

	// Global keys: h hides or shows every amount.
	function keys(e: KeyboardEvent) {
		const el = e.target as HTMLElement | null;
		const typing = !!el && (el instanceof HTMLInputElement || el instanceof HTMLTextAreaElement || el.isContentEditable);
		if (typing || e.ctrlKey || e.metaKey || e.altKey) return;
		if (e.key === 'h') {
			e.preventDefault();
			store.toast(toggleAmounts() ? 'Amounts hidden. Press h to show them.' : 'Amounts shown.', '', undefined, 'amounts');
		}
	}

	// A page saved by the service worker from an older build asks for files the new build no longer
	// has. Drop the saved shell and load the new page, once per tab.
	function staleBuild() {
		try {
			if (sessionStorage.getItem('pw:staleReload')) return;
			sessionStorage.setItem('pw:staleReload', '1');
		} catch {
			/* no storage: reload anyway */
		}
		const done = () => location.reload();
		if ('caches' in window) caches.keys().then((ks) => Promise.all(ks.filter((k) => k.startsWith('pw-shell')).map((k) => caches.delete(k)))).then(done, done);
		else done();
	}
	async function checkBuild() {
		try {
			const res = await fetch('/_app/version.json', { cache: 'no-store' });
			if (!res.ok) return;
			const v = (await res.json()).version;
			if (v && v !== version) {
				const regs = (await navigator.serviceWorker?.getRegistrations?.()) ?? [];
				await Promise.all(regs.map((r) => r.unregister()));
				staleBuild();
			}
		} catch {
			/* offline: keep the saved page */
		}
	}

	onMount(async () => {
		applyPrefs();
		setUnauthorizedHandler(() => (auth = 'out'));
		window.addEventListener('vite:preloadError', (e) => {
			e.preventDefault();
			staleBuild();
		});
		checkBuild();
		// Data saved on this device: draw it at once, and check the session in parallel.
		let early = false;
		try {
			early = !!localStorage.getItem('pw.cachedAt');
		} catch {
			/* no storage */
		}
		if (early) start();
		try {
			const s = await api.get<{ loggedIn: boolean }>('/session');
			if (s.loggedIn) {
				if (!early) start();
			} else auth = 'out';
		} catch {
			// Server not reachable: show the cached data read-only.
			if (!early) start();
			store.offline = true;
		}
	});
</script>

<svelte:window onkeydown={keys} />

{#if auth === 'in'}
	<div class="app" class:wide={store.wide}>
		{#if store.wide}<Rail />{/if}
		<div class="content" bind:this={contentEl}>
			<div class="activity"><Activity /></div>
			<AiCard />
			{@render children()}
		</div>
	</div>
	{#if !store.wide}<TabBar />{/if}
	<LoginDialog />
	{#if store.viewerId}<BillViewer />{/if}
	<CommandPalette />
	{#if store.wide}<KeyHelp />{/if}
{:else if auth === 'out'}
	<Login onlogin={start} />
{/if}
<Toasts />

<style>
	.app.wide {
		display: flex;
		min-height: 100dvh;
	}
	.content {
		flex: 1;
		min-width: 0;
	}
	/* What the line of the AI takes from a page that fills the window. */
	.content:has(:global(.aicard)) {
		--notice-h: 72px;
	}
	.activity {
		position: sticky;
		top: 0;
		z-index: 30;
		padding: 0 8px;
	}
	.activity:empty {
		display: none;
	}
	.app:not(.wide) .content {
		padding-bottom: calc(72px + env(safe-area-inset-bottom));
	}
	.app.wide .activity {
		padding: 12px 24px 0;
	}
	/* Only the floating status pill (or nothing): no room taken. */
	.activity:not(:has(:global(.bar))) {
		padding: 0;
	}
</style>
