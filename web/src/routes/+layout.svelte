<script lang="ts">
	import '#lib/app.css';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { api, onApiEvents } from '#lib/api.ts';
	import { ledger, loadRefs, startLive, stopLive } from '#lib/ledger.svelte.ts';
	import { app, refresh, signedOut } from '#lib/session.svelte.ts';
	import Toast from '#lib/Toast.svelte';
	import TxnSheet from '#lib/TxnSheet.svelte';
	// A big screen keeps the chosen payment open beside the list (Pennywise 1's
	// detail pane) instead of a sheet over it.
	let wide = $state(false);
	$effect(() => {
		const mq = matchMedia('(min-width: 1100px)');
		const f = () => (wide = mq.matches);
		f();
		mq.addEventListener('change', f);
		return () => mq.removeEventListener('change', f);
	});
	import FetchDock from '#lib/FetchDock.svelte';
	import UnlockSheet from '#lib/UnlockSheet.svelte';
	import Logo from '#lib/Logo.svelte';
	import { buzz } from '#lib/haptics.ts';
	import { loadTheme } from '#lib/theme.svelte.ts';
	import { amountsHidden, inr, setAmountsHidden } from '#lib/money.ts';
	import { thisMonth } from '#lib/dates.ts';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();
	const PUBLIC = ['/login', '/signup', '/recover'];
	const isPublic = $derived(PUBLIC.includes(page.url.pathname));
	const path = $derived(page.url.pathname);
	const dock = $derived(wide && !!app.user && !app.locked && path.startsWith("/txns"));

	onApiEvents({
		unauthenticated: () => {
			signedOut();
			stopLive();
			goto('/login');
		},
		locked: () => (app.locked = true)
	});

	refresh();
	loadTheme();

	$effect(() => {
		if (app.ready && !app.user && !isPublic) goto('/login');
	});

	// The live feed and the shared lists run while the vault is open.
	$effect(() => {
		if (app.user && !app.locked && !isPublic) {
			startLive();
			loadRefs().catch(() => {});
		} else {
			stopLive();
		}
	});

	// Pages listen for this to reload after an unlock.
	let unlockCount = $state(0);

	// Five tabs, thumb reach (DESIGN.md §5). Cards joins at build step 7.
	const NAV = [
		{ href: '/', label: 'Home', icon: 'M4 10.5 12 4l8 6.5V19a1 1 0 0 1-1 1h-4.5v-5.5h-5V20H5a1 1 0 0 1-1-1z' },
		{ href: '/txns', label: 'Payments', icon: 'M8 6h12M8 12h12M8 18h12M4 6h.01M4 12h.01M4 18h.01' },
		{ href: '/banks', label: 'Banks', icon: 'M3 10h18M5 10V7l7-4 7 4v3M6 10v8M10 10v8M14 10v8M18 10v8M3 21h18' },
		{ href: '/accounts', label: 'Accounts', icon: 'M3 7h15a3 3 0 0 1 3 3v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM3 7l2-3h11M16 14h2' },
		{ href: '/settings', label: 'More', icon: 'M5 12h.01M12 12h.01M19 12h.01' }
	];
	// The rail has room for the pages that hide in More on the phone.
	const MORE = [
		{ href: '/bills', label: 'Bills' },
		{ href: '/goods', label: 'Items and prices' },
		{ href: '/envelopes', label: 'Envelopes' },
		{ href: '/trips', label: 'Trips' },
		{ href: '/people', label: 'People and splits' },
		{ href: '/recurring', label: 'Recurring' }
	];

	// This month at a glance, at the foot of the rail.
	let month = $state<{ in: number; out: number; review: number } | null>(null);
	$effect(() => {
		void ledger.seq;
		if (!app.user || app.locked || isPublic) return;
		api<{ month: { income_minor: number; expense_minor: number }; to_review: number }>(`/views/overview?month=${thisMonth()}`)
			.then((r) => (month = { in: r.month.income_minor, out: r.month.expense_minor, review: r.to_review }))
			.catch(() => (month = null));
	});

	const current = (href: string) =>
		href === '/' ? path === '/' : path === href || path.startsWith(href + '/');

	// H (not in a text field) hides or shows amounts.
	function key(e: KeyboardEvent) {
		if (e.key !== 'h' && e.key !== 'H') return;
		if (e.ctrlKey || e.metaKey || e.altKey) return;
		const t = e.target as HTMLElement | null;
		if (t && (t.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(t.tagName))) return;
		setAmountsHidden(!amountsHidden);
	}
</script>

<svelte:window onkeydown={key} />

<svelte:head>
	<title>Pennywise</title>
</svelte:head>

{#if app.user && !isPublic}
	<nav class="rail" aria-label="Main">
		<a class="brand" href="/"><Logo size={30} /><span>Pennywise</span></a>
		{#each NAV as n (n.href)}
			<a href={n.href} aria-current={current(n.href) ? 'page' : undefined}>
				<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d={n.icon} /></svg>{n.label}
			</a>
		{/each}
		<div class="group">
			{#each MORE as n (n.href)}
				<a class="sub" href={n.href} aria-current={current(n.href) ? 'page' : undefined}>{n.label}</a>
			{/each}
		</div>
		{#if app.user.role === 'admin'}
			<a href="/admin" aria-current={current('/admin') ? 'page' : undefined}>
				<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M12 3 4 6v6c0 4.5 3.4 8.2 8 9 4.6-.8 8-4.5 8-9V6z" /></svg>Admin
			</a>
		{/if}
		{#if month}
			<div class="glance">
				<span class="glbl">This month</span>
				<div class="gl"><span>Spent</span><b class="num">{inr(month.out)}</b></div>
				<div class="gl"><span>Came in</span><b class="num">{inr(month.in)}</b></div>
				{#if month.review > 0}<a class="sub review" href="/review">{month.review} to review</a>{/if}
			</div>
		{/if}
	</nav>
{/if}

<main class:widepage={/^\/(goods|envelopes|trips|people)/.test(path)} class:fullpage={path.startsWith('/bills')} class:docked={dock} class:with-tabs={app.user && !isPublic} class:home={path === '/'} class:public={isPublic}>
	{#if isPublic}
		<div class="welcome">
			<Logo size={64} tile />
			<span>Pennywise</span>
			<p>Your family khata, private to you.</p>
		</div>
	{/if}
	{#if app.ready && (app.user || isPublic)}
		{#key unlockCount}
			{@render children()}
		{/key}
	{:else if app.ready}
		<p class="muted">Loading…</p>
	{/if}
</main>

{#if app.user && !isPublic}
	<nav class="tabs" aria-label="Main">
		{#each NAV as n (n.href)}
			<a href={n.href} aria-current={current(n.href) ? 'page' : undefined} onclick={() => !current(n.href) && buzz('tap')}>
				<span class="pill"><svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d={n.icon} /></svg></span>{n.label}
			</a>
		{/each}
	</nav>
{/if}

{#if app.user && !app.locked && !isPublic}
	<FetchDock />
	{#if dock}
		<aside class="dock">
			{#if ledger.openTxn}
				{#key ledger.openTxn}<TxnSheet id={ledger.openTxn} docked />{/key}
			{:else}
				<div class="dock-hint">
					<p>Pick a payment to see its category, bill, note and split here.</p>
					<dl class="keys">
						<dt><kbd>/</kbd></dt><dd>Search</dd>
						<dt><kbd>↑</kbd> <kbd>↓</kbd></dt><dd>Move between payments</dd>
						<dt><kbd>F2</kbd></dt><dd>Edit name, category, note</dd>
						<dt><kbd>I</kbd></dt><dd>Explain</dd>
						<dt><kbd>R</kbd></dt><dd>Mark reviewed</dd>
						<dt><kbd>Esc</kbd></dt><dd>Close</dd>
					</dl>
				</div>
			{/if}
		</aside>
	{:else if ledger.openTxn}
		{#key ledger.openTxn}<TxnSheet id={ledger.openTxn} />{/key}
	{/if}
	<Toast />
{/if}

{#if app.user && app.locked && !isPublic}
	<UnlockSheet onunlocked={() => unlockCount++} />
{/if}

<style>
	main {
		max-width: 720px;
		margin: 0 auto;
		padding: calc(var(--s-5) + env(safe-area-inset-top)) var(--side) var(--s-8);
	}
	main.widepage {
		max-width: 1180px;
	}
	main.fullpage {
		max-width: 1680px;
	}
	main.docked {
		max-width: none;
		margin-right: var(--dock-w);
		padding-inline: var(--s-6);
	}
	.dock {
		position: fixed;
		top: 0;
		right: 0;
		bottom: 0;
		width: var(--dock-w);
		background: var(--raised);
		border-left: 1px solid var(--line);
		z-index: 5;
	}
	:global(:root) {
		--dock-w: 360px;
	}
	@media (min-width: 1240px) {
		:global(:root) {
			--dock-w: 400px;
		}
	}
	.keys {
		display: grid;
		grid-template-columns: max-content 1fr;
		gap: var(--s-2) var(--s-3);
		margin: var(--s-4) 0 0;
		text-align: left;
		font-size: var(--t-sm);
	}
	.keys dd {
		margin: 0;
	}
	kbd {
		display: inline-block;
		min-width: 22px;
		padding: 1px 6px;
		border: 1px solid var(--line);
		border-radius: 6px;
		font: inherit;
		font-size: 12px;
		text-align: center;
		color: var(--fg);
	}
	.dock-hint {
		display: grid;
		place-content: center;
		height: 100%;
		padding: var(--s-8);
		text-align: center;
		color: var(--muted);
	}
	main.home {
		padding-top: 0;
		max-width: none;
		padding-inline: 0;
	}
	main.with-tabs {
		padding-bottom: calc(92px + env(safe-area-inset-bottom));
	}
	main.public {
		max-width: 440px;
		padding-top: calc(var(--s-8) + env(safe-area-inset-top));
	}

	.welcome {
		display: grid;
		justify-items: center;
		gap: var(--s-2);
		margin-bottom: var(--s-6);
		text-align: center;
	}
	.welcome span {
		font-family: var(--brand);
		font-size: 30px;
		font-weight: 700;
		line-height: 1;
		margin-top: var(--s-2);
	}
	.welcome p {
		margin: 0;
		color: var(--muted);
	}
	main.public :global(.card) {
		border: 0;
		padding-top: 0;
	}

	/* Phone: bottom tab bar. */
	.tabs {
		position: fixed;
		left: 0;
		right: 0;
		bottom: 0;
		z-index: 6;
		display: grid;
		grid-template-columns: repeat(5, 1fr);
		background: var(--bg);
		border-top: 1px solid var(--line);
		padding: 6px var(--s-1) calc(6px + env(safe-area-inset-bottom));
	}
	.tabs a {
		display: grid;
		justify-items: center;
		gap: 3px;
		min-height: 52px;
		font-size: var(--t-xs);
		font-weight: 600;
		color: var(--muted);
		text-decoration: none;
	}
	.pill {
		display: grid;
		place-items: center;
		width: 56px;
		height: 30px;
		border-radius: 999px;
		transition:
			background var(--t-mid) var(--ease-out),
			transform var(--t-fast) var(--ease-out);
	}
	.tabs a:active .pill {
		transform: scale(0.92);
		background: var(--press);
	}
	.tabs a[aria-current='page'] {
		color: var(--accent-ink);
	}
	.tabs a[aria-current='page'] .pill {
		background: rgb(var(--accent-rgb) / 0.16);
	}

	/* Wide screen: a left rail instead of the tab bar. */
	.rail {
		display: none;
	}
	@media (min-width: 900px) {
		.tabs {
			display: none;
		}
		main.with-tabs {
			padding-bottom: var(--s-8);
			margin-left: 232px;
		}
		main.home {
			margin-left: 232px;
		}
		.rail {
			position: fixed;
			inset: 0 auto 0 0;
			width: 232px;
			display: flex;
			flex-direction: column;
			gap: 2px;
			padding: var(--s-5) var(--s-3);
			background: var(--cover);
			z-index: 6;
			overflow-y: auto;
		}
		.rail::after {
			content: '';
			position: absolute;
			top: 0;
			bottom: 0;
			right: 0;
			width: 3px;
			background: repeating-linear-gradient(180deg, var(--cover-accent) 0 8px, transparent 8px 13px);
		}
		.rail a {
			display: flex;
			align-items: center;
			gap: var(--s-3);
			min-height: 46px;
			padding: 0 var(--s-3);
			border-radius: var(--radius-sm);
			color: var(--on-cover-muted);
			text-decoration: none;
			font-weight: 600;
		}
		.rail a:hover {
			background: rgb(255 255 255 / 0.06);
		}
		.rail a[aria-current='page'] {
			color: var(--cover-accent);
			background: rgb(255 255 255 / 0.08);
		}
		.rail .group {
			display: grid;
			gap: 0;
			margin: var(--s-3) 0;
			padding-top: var(--s-3);
			border-top: 1px solid rgb(255 255 255 / 0.08);
		}
		.rail a.sub {
			min-height: 36px;
			padding-left: calc(var(--s-3) + 20px + var(--s-3));
			font-weight: 500;
			font-size: var(--t-sm);
		}
		.rail .glance {
			margin-top: auto;
			display: grid;
			gap: 4px;
			padding: var(--s-3);
			border-radius: var(--radius-sm);
			background: rgb(255 255 255 / 0.05);
			color: var(--on-cover-muted);
			font-size: var(--t-sm);
		}
		.rail .glbl {
			font-size: 11px;
			font-weight: 700;
			letter-spacing: 0.08em;
			text-transform: uppercase;
		}
		.rail .gl {
			display: flex;
			justify-content: space-between;
		}
		.rail .gl b {
			color: var(--on-cover);
		}
		.rail .glance a.review {
			padding-left: 0;
			min-height: 32px;
			color: var(--cover-accent);
		}
		.rail .brand {
			font-family: var(--brand);
			font-size: 22px;
			font-weight: 700;
			color: var(--on-cover);
			margin-bottom: var(--s-4);
		}
		.rail .brand:hover {
			background: none;
		}
	}
</style>
