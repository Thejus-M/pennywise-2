<script lang="ts">
	import '#lib/tokens.css';
	import { onDestroy, onMount } from 'svelte';
	import { startTouch } from '#lib/touch.ts';
	import { report } from '#lib/fault.ts';
	import { version } from '$app/env';
	import { afterNavigate } from '$app/navigation';
	import { reduced } from '#lib/motion.ts';
	import { store } from '#lib/store.svelte.ts';
	import { api, setUnauthorizedHandler } from '#lib/api.ts';
	import * as autolock from '#lib/autolock.ts';
	import * as finger from '#lib/auth/fingerprint.ts';
	import * as device from '#lib/device.ts';
	import { logOutHere, loggedOutHere } from '#lib/p2/bridge.ts';
	import { install } from '#lib/install.svelte.ts';
	import { applyPrefs, toggleAmounts } from '#lib/prefs.ts';
	import NetAsk from '#lib/settings/NetAsk.svelte';
	import PdfPassword from '#lib/receipts/PdfPassword.svelte';
	import Toasts from '#lib/ui/Toasts.svelte';
	import Login from '#lib/sections/Login.svelte';
	import Rail from '#lib/shell/Rail.svelte';
	import Activity from '#lib/shell/Activity.svelte';
	import * as uiTime from '#lib/ui-time.ts';
	import HeldSplits from '#lib/receipts/HeldSplits.svelte';
	import BillDock from '#lib/shell/BillDock.svelte';
	import FetchDock from '#lib/shell/FetchDock.svelte';
	import LoginDialog from '#lib/shell/LoginDialog.svelte';
	import CommandPalette from '#lib/shell/CommandPalette.svelte';
	import TabBar from '#lib/shell/TabBar.svelte';
	import KeyHelp from '#lib/shell/KeyHelp.svelte';
	import AiCard from '#lib/shell/AiCard.svelte';
	import BillViewer from '#lib/receipts/BillViewer.svelte';

	let { children } = $props();
	if (typeof window !== 'undefined') install.listen();
	let auth = $state<'checking' | 'in' | 'out'>('checking');

	let started = false;
	function start() {
		if (started) return;
		started = true;
		auth = 'in';
		store.init();
	}
	let note = $state('');
	/** The session is over: the saved data closes, and nothing stays on the page. */
	function out() {
		if (auth === 'out') return;
		if (auth === 'in' && store.offline) note = 'Pennywise answers again. Log in to get your new payments.';
		auth = 'out';
		store.stop();
		device.lock();
	}
	/** `offline`: the password opened the data saved on this device. */
	async function onlogin(offline = false) {
		autolock.fresh();
		// The page held another session before: start clean.
		if (started) return location.reload();
		await moveOld();
		start();
		store.offline = offline;
	}
	/** Older versions kept the data in plain text: what the server cannot send again moves, the rest goes. */
	async function moveOld() {
		try {
			for (const [old, name] of [['pw.pendingLinks', 'pendingLinks'], ['pw.filter', 'filter']]) {
				const v = localStorage.getItem(old);
				if (v && device.ready() && !(await device.getSaved(name))) await device.setSaved(name, v);
			}
			for (const k of ['pw.snapshot', 'pw.etag', 'pw.cachedAt', 'pw.banks', 'pw.about', 'pw.pendingLinks', 'pw.filter']) localStorage.removeItem(k);
			indexedDB.deleteDatabase('penniwise');
		} catch {
			/* no storage */
		}
	}

	// Pose to pose: the new page eases in once it is drawn. No view transition: that froze the old page
	// until the new one (a long list) was built, so a switch felt stuck. The animation runs on the
	// compositor, so it costs nothing while the page renders.
	let contentEl = $state<HTMLElement>();
	// Same route and same params: only the query changed (a filter), so no fade.
	const samePage = (nav: { from: { route: { id: string | null }; params: Record<string, string> | null } | null; to: { route: { id: string | null }; params: Record<string, string> | null } | null }) =>
		!!nav.from && !!nav.to && nav.from.route.id === nav.to.route.id && JSON.stringify(nav.from.params) === JSON.stringify(nav.to.params);
	onMount(() => uiTime.start(() => auth === 'in'));
	afterNavigate((nav) => {
		if (!samePage(nav)) uiTime.onPage(nav.to?.route.id);
		// Another tab of the same page replaces the address: there is no step to go back to.
		if (nav.from && !samePage(nav)) {
			store.navigated = true;
			store.endSelect(); // ticks belong to the page they were made on
		}
		if (nav.type === 'enter' || !contentEl || reduced() || samePage(nav) || (store.wide && [nav.from, nav.to].every((x) => x?.route.id?.startsWith('/settings')))) return;
		// opacity only: a transform here would move every fixed bar and sheet inside the page while it runs
		contentEl.animate([{ opacity: 0 }, { opacity: 1 }], { duration: 220, easing: 'cubic-bezier(0.16, 1, 0.3, 1)' });
	});

	// The loading page (app.html) fades out once there is something to show: the login, or the first data.
	$effect(() => {
		if (auth === 'checking' || (auth === 'in' && store.loading && !store.snap && !store.offline)) return;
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

	// A page of an older build asks for files that the new build no longer has: load the new page, once.
	function staleBuild() {
		try {
			if (sessionStorage.getItem('pw:staleReload')) return;
			sessionStorage.setItem('pw:staleReload', '1');
		} catch {
			/* no storage: reload anyway */
		}
		location.reload();
	}
	async function checkBuild() {
		try {
			const res = await fetch('/_app/version.json', { cache: 'no-store' });
			if (!res.ok) return;
			const v = (await res.json()).version;
			if (!v || v === version) return;
			// The service worker takes the new build in the background; the line offers the reload.
			(await navigator.serviceWorker?.getRegistration())?.update().catch(() => undefined);
			store.newVersion = true;
			// Nothing is open on the login page: take the new build now, there is no line for it there.
			if (auth === 'out') staleBuild();
		} catch {
			/* offline: keep the saved page */
		}
	}

	/** The app was left for longer than the user allows: lock, or end the session. */
	async function shut() {
		if (autolock.choice().how === 'out') {
			logOutHere();
			await autolock.lockNow();
			await api.post('/logout').catch(() => null);
		} else await autolock.lockNow();
		out();
	}
	let beat: ReturnType<typeof setInterval> | undefined;
	onDestroy(() => clearInterval(beat));
	function watchLeaving() {
		// Android can end the app without a word: the next start sees when it was last in use.
		beat = setInterval(() => { if (auth === 'in' && !document.hidden) autolock.beat(store.anyFetching); }, 1000);
		// The camera and the file picker open over the page.
		document.addEventListener('click', (e) => { if ((e.target as HTMLElement)?.matches?.('input[type=file]')) autolock.hold(60_000); }, true);
		for (const done of ['change', 'cancel']) document.addEventListener(done, (e) => { if ((e.target as HTMLElement)?.matches?.('input[type=file]')) autolock.release(); }, true);
		// Another window of the app went away while this one is in use: that is not leaving.
		window.addEventListener('storage', (e) => {
			if (e.key === 'pw.leftAt' && e.newValue && !document.hidden && auth === 'in') void autolock.back();
		});
		document.addEventListener('visibilitychange', () => {
			// The server locked it while the page was away: a log out still has to end the session.
			if (auth === 'out' && !document.hidden && autolock.choice().how === 'out' && autolock.over()) return void shut().then(() => location.reload());
			if (auth !== 'in') return;
			if (document.hidden) return autolock.left(store.anyFetching);
			if (!autolock.over()) return void autolock.back();
			// Nothing of the page may be seen while the server answers.
			hiding = true;
			void shut().finally(() => (hiding = false));
		});
	}
	let hiding = $state(false);

	onMount(startTouch);
	// A phone has no console: a fault of the page goes to the server's log, without any data.
	onMount(() => {
		const err = (e: ErrorEvent) => report(e.error ?? e.message);
		const rej = (e: PromiseRejectionEvent) => report(e.reason);
		addEventListener('error', err);
		addEventListener('unhandledrejection', rej);
		return () => {
			removeEventListener('error', err);
			removeEventListener('unhandledrejection', rej);
		};
	});
	onMount(() => {
		// The installed app on a phone stays upright (an older installation still says it may turn).
		const o = screen.orientation as ScreenOrientation & { lock?: (o: string) => Promise<void> };
		const upright = () => {
			if (document.hidden || !install.inApp || Math.min(screen.width, screen.height) >= 600) return;
			o?.lock?.('portrait').catch(() => undefined);
		};
		upright();
		// Android forgets it while another app is in front.
		document.addEventListener('visibilitychange', upright);
		return () => document.removeEventListener('visibilitychange', upright);
	});
	onMount(async () => {
		applyPrefs();
		setUnauthorizedHandler(out);
		window.addEventListener('vite:preloadError', (e) => {
			e.preventDefault();
			staleBuild();
		});
		// This page started well: a later update may reload it once more.
		setTimeout(() => sessionStorage.removeItem('pw:staleReload'), 15_000);
		checkBuild();
		store.onback = checkBuild;
		document.addEventListener('visibilitychange', () => {
			if (!document.hidden) checkBuild();
		});
		// Data saved on this device: draw it at once, and check the session in parallel.
		const late = autolock.over((performance.getEntriesByType('navigation')[0] as PerformanceNavigationTiming)?.type === 'reload', Date.now(), true, await autolock.another());
		watchLeaving();
		let saved = await device.openDevice();
		if (late) {
			if (autolock.choice().how === 'out') logOutHere();
			// The session check below gives the token that the lock needs.
			await device.lock();
			saved = null;
		}
		if (saved && loggedOutHere()) {
			await device.lock();
			saved = null;
		}
		if (saved) start();
		try {
			const s = await api.get<{ loggedIn: boolean; username: string }>('/session');
			if (late) return void (await shut());
			if (!s.loggedIn) return out();
			void autolock.back();
			if (saved && saved !== s.username) {
				// Another user logged in from another tab: nothing of the first one stays.
				await device.lock();
				await device.claim(s.username);
				return location.reload();
			}
			await device.claim(s.username);
			await moveOld();
			start();
		} catch {
			store.offline = true;
			if (late) autolock.owe();
			// Nothing open here: the password can open what is saved.
			if (!saved) auth = 'out';
		}
	});
</script>

<svelte:window onkeydown={keys} />

{#if auth === 'in' && !hiding}
	<div class="app" class:wide={store.wide}>
		{#if store.wide}<Rail />{/if}
		<div class="content" bind:this={contentEl}>
			<div class="activity"><Activity /></div>
			<AiCard />
			{@render children()}
		</div>
	</div>
	{#if !store.wide}<TabBar />{/if}
	<FetchDock />
	<HeldSplits />
		<BillDock />
	<LoginDialog />
	{#if store.viewerId}<BillViewer />{/if}
	<CommandPalette />
	{#if store.wide}<KeyHelp />{/if}
{:else if auth === 'out'}
	<Login {onlogin} {note} />
{/if}
<Toasts />
{#if store.pdfAsk}<PdfPassword />{/if}
<NetAsk />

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
	/* The status line above it (a fetch, a refresh that failed). */
	.app.wide .content:has(> .activity :global(.bar)) {
		--bar-h: 60px;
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
		padding-bottom: calc(var(--tabbar-h, 72px) + var(--dock-all, 0px));
	}
	/* Not for a page that fills the window: its lists scroll inside themselves. */
	.app.wide .content:not(:has(:global(.fills-window))) {
		padding-bottom: var(--dock-all, 0px);
	}
	.app.wide .activity {
		padding: 12px 24px 0;
	}
	/* Only the floating status pill (or nothing): no room taken. */
	.activity:not(:has(:global(.bar))) {
		padding: 0;
	}
</style>
