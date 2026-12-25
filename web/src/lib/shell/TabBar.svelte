<script lang="ts">
	import { amounts } from '#lib/amounts.svelte.ts';
	// Bottom tab bar for phones (< 900px): Home, Insights, Transactions,
	// Bills, and More (a sheet with the other pages and the look settings).
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { modal } from '#lib/modal.ts';
	import { store } from '#lib/store.svelte.ts';
	import { glide, press, fadeQuick, sheet as sheetIn } from '#lib/motion.ts';
	import { install } from '#lib/install.svelte.ts';
	import { getPref, setThemeAnimated, toggleAmounts } from '#lib/prefs.ts';

	const tabs = [
		{ href: '/', label: 'Home', icon: 'M3 11.5 12 4l9 7.5V20a1 1 0 0 1-1 1h-5v-6h-6v6H4a1 1 0 0 1-1-1z' },
		{ href: '/insights', label: 'Insights', icon: 'M4 20V10M10 20V4M16 20v-7M22 20H2' },
		{ href: '/transactions', label: 'Transactions', icon: 'M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01' },
		{ href: '/bills', label: 'Bills', icon: 'M3 7a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM3 10h18M7 15h4' }
	];
	const more = [
		{ href: '/accounts', label: 'Accounts', icon: 'M3 10 12 4l9 6M5 10v8M19 10v8M9 10v8M15 10v8M3 20h18' },
		{ href: '/items', label: 'Items', icon: 'M4 7l8-4 8 4-8 4zM4 7v10l8 4 8-4V7M12 11v10' },
		{ href: '/receipts', label: 'Receipts', icon: 'M7 3h10v18l-2.5-1.6L12 21l-2.5-1.6L7 21z M9.5 8h5 M9.5 11.5h5 M9.5 15h3' },
		{ href: '/bills#recurring', label: 'Recurring', icon: 'M17 2l4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 0 1-3 3H3' },
		{ href: '/activity', label: 'Activity', icon: 'M12 8v4l3 2M3 12a9 9 0 1 0 3-6.7M3 4v4h4' },
		{ href: '/people', label: 'People', icon: 'M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M9 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75' },
		{ href: '/vehicles', label: 'Vehicles', icon: 'M4 16v-3.5l2-5A2 2 0 0 1 7.9 6h8.2A2 2 0 0 1 18 7.5l2 5V16a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1zM4.5 12h15M7.5 14.5h.01M16.5 14.5h.01M6 17v2M18 17v2' },
		{ href: '/trips', label: 'Trips', icon: 'M2.5 19h19M3.5 15l4.5-1.5L17 5.5a2 2 0 0 1 2.8 2.8L11 17l-5 1.5zM8 13.5 5 11l2-1 3 2' },
		{ href: '/settings', label: 'Settings', icon: 'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM4 12h2M18 12h2M12 4v2M12 18v2M6.3 6.3l1.4 1.4M16.3 16.3l1.4 1.4M6.3 17.7l1.4-1.4M16.3 7.7l1.4-1.4' }
	];
	const current = (href: string) => (href.includes('#') ? false : href === '/' ? page.url.pathname === '/' : page.url.pathname.startsWith(href));
	const moreOn = $derived(more.some((m) => current(m.href)));

	let open = $state(false);
	function toggle() {
		open = !open;
	}
	const close = () => (open = false);
	// The open sheet is one step in the history: the page that comes takes its place, so Back does not stop at it.
	function leave(e: MouseEvent, href: string) {
		if (!open || e.metaKey || e.ctrlKey || e.button) return;
		e.preventDefault();
		if (page.url.pathname + page.url.hash === href) {
			close();
			// Already there, but maybe scrolled away. The open menu holds the page still, so after it.
			if (page.url.hash) setTimeout(() => document.querySelector(page.url.hash)?.scrollIntoView({ block: 'start' }), 60);
			return;
		}
		goto(href, { replaceState: true });
	}
	let theme = $state(getPref('theme'));
	const hidden = $derived(amounts.hidden);
	function cycleTheme(e?: MouseEvent) {
		const order = ['system', 'dark', 'light'];
		theme = order[(order.indexOf(theme) + 1) % order.length];
		setThemeAnimated(theme, e);
	}
	$effect(() => {
		page.url.pathname;
		open = false;
	});
	// The bar's real height for sheets that sit above it (the filter sheet): --tabbar-h on <html>.
	function publishHeight(node: HTMLElement) {
		const set = () => document.documentElement.style.setProperty('--tabbar-h', node.offsetHeight + 'px');
		const ro = new ResizeObserver(set);
		ro.observe(node);
		set();
		return { destroy: () => { ro.disconnect(); document.documentElement.style.removeProperty('--tabbar-h'); } };
	}
</script>

{#if open}
	<button class="scrim" aria-label="Close menu" onclick={close} transition:fadeQuick></button>
	<div class="sheet" role="dialog" aria-modal="true" aria-label="More" tabindex="-1" use:modal={{ onclose: close }} transition:sheetIn>
		{#each more as m, i (m.href)}
			<a href={m.href} onclick={(e) => leave(e, m.href)} class:on={current(m.href)} class="stagger-in" style="--i: {i}" use:press>
				<svg viewBox="0 0 24 24" aria-hidden="true"><path d={m.icon} /></svg>
				<span>{m.label}</span>
				{#if m.href === '/receipts' && store.toLink > 0}<span class="badge">{store.toLink}</span>{/if}
			</a>
		{/each}
		<button class="stagger-in" style="--i: 3" onclick={() => toggleAmounts()} use:press aria-pressed={hidden}>
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d={hidden ? 'M3 3l18 18M10.6 10.6a2 2 0 0 0 2.8 2.8M9.4 5.2A9.7 9.7 0 0 1 12 5c5 0 9 5 9 7a12 12 0 0 1-2.6 3.4M6.1 6.1C3.9 7.6 3 10.4 3 12c0 2 4 7 9 7a9.5 9.5 0 0 0 4.3-1' : 'M3 12s3.5-7 9-7 9 7 9 7-3.5 7-9 7-9-7-9-7z M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z'} /></svg>
			<span>{hidden ? 'Show amounts' : 'Hide amounts'}</span>
		</button>
		<button class="stagger-in" style="--i: 4" onclick={(e) => cycleTheme(e)} use:press>
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3a9 9 0 1 0 9 9 7 7 0 0 1-9-9z" /></svg>
			<span>Theme: {theme}</span>
		</button>
		<button class="stagger-in" style="--i: 5" onclick={() => { open = false; store.fetchOrShow(); }} disabled={store.offline} use:press>
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M20 12a8 8 0 1 1-2.3-5.6M20 4v5h-5" /></svg>
			<span>{store.anyFetching ? 'Show the fetch' : 'Fetch all banks'}</span>
		</button>
		{#if !install.inApp && !install.done}
			<!-- One tap where the browser can; else the steps in Settings. -->
			<a class="stagger-in" style="--i: 6" href="/settings/app" use:press onclick={(e) => { if (install.ready) { e.preventDefault(); open = false; install.ask(); } }}>
				<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11M7.5 10.5 12 15l4.5-4.5M5 20h14" /></svg>
				<span>Install app</span>
			</a>
		{/if}
	</div>
{/if}

<nav class="tabbar" aria-label="Main" use:glide={{ active: '.on .pill', radius: '15px' }} use:publishHeight>
	{#each tabs as t (t.href)}
		<a href={t.href} onclick={(e) => leave(e, t.href)} class:on={current(t.href)} aria-current={current(t.href) ? 'page' : undefined} use:press>
			<span class="pill">
				<svg viewBox="0 0 24 24" aria-hidden="true"><path d={t.icon} /></svg>
				{#if t.href === '/transactions' && store.toReview > 0 && !store.cashewTracks}<span class="badge">{store.toReview > 99 ? '99+' : store.toReview}</span>{/if}
				{#if t.href === '/bills' && store.recurringLate > 0}<span class="badge late" title="{store.recurringLate} recurring {store.recurringLate === 1 ? 'payment is' : 'payments are'} overdue">{store.recurringLate}</span>{/if}
				{#if t.href === '/bills' && store.anyBillDue}<span class="dot" aria-label="A card bill is unpaid"></span>{/if}
			</span>
			<span class="label">{t.label}</span>
		</a>
	{/each}
	<button class:on={open || moreOn} aria-expanded={open} use:press onclick={toggle}>
		<span class="pill">
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h.01M12 12h.01M19 12h.01" /></svg>
			{#if store.toLink > 0}<span class="dot accent"></span>{/if}
		</span>
		<span class="label">More</span>
	</button>
</nav>

<style>
	.tabbar {
		position: fixed;
		left: 0;
		right: 0;
		bottom: 0;
		z-index: 40;
		display: grid;
		grid-template-columns: repeat(5, 1fr);
		padding: 6px 4px calc(6px + env(safe-area-inset-bottom));
		background: var(--sunken);
		border-top: 1px solid var(--sep);
	}
	.tabbar a,
	.tabbar button {
		display: grid;
		justify-items: center;
		gap: 2px;
		min-height: 52px;
		padding: 2px 0;
		color: var(--dim-2);
		font-size: 11px;
		font-weight: 600;
		letter-spacing: -0.01em;
		white-space: nowrap;
		text-decoration: none;
		background: none;
		border: 0;
	}
	.tabbar .on {
		color: var(--fg);
	}
	.pill {
		position: relative;
		width: 56px;
		height: 30px;
		border-radius: 15px;
		display: grid;
		place-items: center;
		transition: background-color 150ms var(--ease);
	}
	.tabbar .on .pill {
		color: var(--accent-text);
		transition: color var(--t-mid) var(--ease-out);
	}
	/* The icon of the tab you land on lifts and settles. */
	@keyframes land {
		40% {
			transform: translateY(-3px) scale(1.08);
		}
	}
	.tabbar .on .pill svg {
		animation: land var(--t-xslow) var(--ease-spring);
	}
	svg {
		width: 22px;
		height: 22px;
		fill: none;
		stroke: currentColor;
		stroke-width: 1.8;
		stroke-linecap: round;
		stroke-linejoin: round;
	}
	.badge {
		position: absolute;
		top: -5px;
		right: 0;
		min-width: 18px;
		height: 18px;
		padding: 0 5px;
		border-radius: var(--r-sm);
		background: var(--accent);
		color: var(--on-accent);
		font-size: 11px;
		font-weight: 700;
		display: grid;
		place-items: center;
	}
	.dot {
		position: absolute;
		top: 2px;
		right: 12px;
		width: 9px;
		height: 9px;
		border-radius: 50%;
		background: var(--debit);
	}
	.dot.accent {
		background: var(--accent);
	}
	.scrim {
		position: fixed;
		inset: 0;
		z-index: 38;
		background: var(--scrim);
		border: 0;
	}
	.sheet {
		position: fixed;
		right: 8px;
		left: 8px;
		bottom: calc(72px + env(safe-area-inset-bottom));
		z-index: 39;
		display: grid;
		gap: 2px;
		padding: 8px;
		border-radius: var(--r-lg);
		background: var(--raised);
		box-shadow: var(--elev);
	}
	.sheet a,
	.sheet button {
		position: relative;
		display: flex;
		align-items: center;
		gap: 14px;
		min-height: 48px;
		padding: 0 14px;
		border-radius: var(--r-md);
		color: var(--fg);
		font-size: 15px;
		font-weight: 600;
		text-decoration: none;
		background: none;
		border: 0;
		text-align: left;
	}
	.sheet .on {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.sheet button:disabled {
		opacity: 0.5;
	}
	.sheet .badge {
		position: static;
		margin-left: auto;
	}
	.badge.late { background: var(--debit); color: var(--on-debit); }
</style>
