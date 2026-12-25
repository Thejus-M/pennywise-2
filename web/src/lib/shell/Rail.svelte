<script lang="ts">
	import { amounts } from '#lib/amounts.svelte.ts';
	import FetchGlyph from '#lib/ui/FetchGlyph.svelte';
	// Left navigation rail for the app layout (≥ 900px).
	import { page } from '$app/state';
	import { store } from '#lib/store.svelte.ts';
	import { glide, press, replay } from '#lib/motion.ts';
	import { install } from '#lib/install.svelte.ts';
	import { toggleAmounts } from '#lib/prefs.ts';

	const hidden = $derived(amounts.hidden);

	// Secondary action: the review badge pulses once when the count grows.
	let badgeEl = $state<HTMLElement>();
	let lastCount = store.toReview;
	$effect(() => {
		const n = store.toReview;
		if (n > lastCount) replay(badgeEl, 'pulse');
		lastCount = n;
	});

	const items = [
		{ href: '/', label: 'Home', icon: 'M3 11.5 12 4l9 7.5V20a1 1 0 0 1-1 1h-5v-6h-6v6H4a1 1 0 0 1-1-1z' },
		{ href: '/transactions', label: 'Transactions', icon: 'M9 6h11M9 12h11M9 18h11M4.5 6h.01M4.5 12h.01M4.5 18h.01' },
		{ href: '/receipts', label: 'Receipts', icon: 'M7 3h10v18l-2.5-1.6L12 21l-2.5-1.6L7 21z M9.5 8h5 M9.5 11.5h5 M9.5 15h3' },
		{ href: '/items', label: 'Items', icon: 'M4 7l8-4 8 4-8 4zM4 7v10l8 4 8-4V7M12 11v10' },
		{ href: '/activity', label: 'Activity', icon: 'M12 8v4l3 2M3 12a9 9 0 1 0 3-6.7M3 4v4h4' },
		{ href: '/people', label: 'People', icon: 'M16 21v-2a4 4 0 0 0-4-4H6a4 4 0 0 0-4 4v2M9 3a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM22 21v-2a4 4 0 0 0-3-3.87M16 3.13a4 4 0 0 1 0 7.75' },
		{ href: '/vehicles', label: 'Vehicles', icon: 'M4 16v-3.5l2-5A2 2 0 0 1 7.9 6h8.2A2 2 0 0 1 18 7.5l2 5V16a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1zM4.5 12h15M7.5 14.5h.01M16.5 14.5h.01M6 17v2M18 17v2' },
		{ href: '/trips', label: 'Trips', icon: 'M2.5 19h19M3.5 15l4.5-1.5L17 5.5a2 2 0 0 1 2.8 2.8L11 17l-5 1.5zM8 13.5 5 11l2-1 3 2' },
		{ href: '/bills', label: 'Bills', icon: 'M3 7a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v10a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2zM3 10h18M7 15h4' },
		{ href: '/accounts', label: 'Accounts', icon: 'M3 10 12 4l9 6M5 10v8M19 10v8M9 10v8M15 10v8M3 20h18' },
		{ href: '/settings', label: 'Settings', icon: 'M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6zM19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z' }
	];
	const current = (href: string) => (href === '/' ? page.url.pathname === '/' : page.url.pathname.startsWith(href));
	const badge = (href: string) =>
		href === '/transactions' && store.toReview > 0 && !store.cashewTracks
			? store.toReview > 99
				? '99+'
				: String(store.toReview)
			: href === '/receipts' && store.toLink > 0
				? String(store.toLink)
				: '';
</script>

<nav class="rail" aria-label="Main">
	<a class="logo" href="/" aria-label="pennywise home"><img src="/icon.svg" alt="" width="34" height="34" /></a>
	<ul use:glide={{ active: 'a.on .pill', radius: '16px' }}>
		{#each items as it (it.href)}
			<li>
				<a href={it.href} class:on={current(it.href)} aria-current={current(it.href) ? 'page' : undefined} use:press>
					<span class="pill">
						<svg viewBox="0 0 24 24" aria-hidden="true"><path d={it.icon} /></svg>
						{#if badge(it.href) && it.href === '/transactions'}<span class="badge" bind:this={badgeEl}>{badge(it.href)}</span>
						{:else if badge(it.href)}<span class="badge">{badge(it.href)}</span>{/if}
						{#if it.href === '/bills' && store.recurringLate > 0}<span class="badge late" title="{store.recurringLate} recurring {store.recurringLate === 1 ? 'payment is' : 'payments are'} overdue">{store.recurringLate}</span>{/if}
						{#if it.href === '/bills' && store.anyBillDue}<span class="dot" aria-label="A card bill is unpaid"></span>{/if}
					</span>
					<span class="label">{it.label}</span>
				</a>
			</li>
		{/each}
	</ul>
	{#if install.ready}
		<button class="eye" title="Install pennywise as an app" aria-label="Install app" use:press onclick={() => install.ask()}>
			<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M12 4v11M7.5 10.5 12 15l4.5-4.5M5 20h14" /></svg>
		</button>
	{/if}
	<button class="eye" title={hidden ? 'Show amounts (H)' : 'Hide amounts (H)'} aria-label={hidden ? 'Show amounts' : 'Hide amounts'} aria-pressed={hidden} use:press onclick={() => toggleAmounts()}>
		<svg viewBox="0 0 24 24" aria-hidden="true"><path d={hidden ? 'M3 3l18 18M10.6 10.6a2 2 0 0 0 2.8 2.8M9.4 5.2A9.7 9.7 0 0 1 12 5c5 0 9 5 9 7a12 12 0 0 1-2.6 3.4M6.1 6.1C3.9 7.6 3 10.4 3 12c0 2 4 7 9 7a9.5 9.5 0 0 0 4.3-1' : 'M3 12s3.5-7 9-7 9 7 9 7-3.5 7-9 7-9-7-9-7z M12 15a3 3 0 1 0 0-6 3 3 0 0 0 0 6z'} /></svg>
	</button>
	<span class="kbd-hint" title="Command palette (? for every key)">Ctrl K · ?</span>
	<button
		class="fetch"
		class:spin={store.anyFetching}
			class:ok={store.fetchOutcome?.ok === true}
		disabled={store.offline}
		title={store.anyFetching ? 'Show the fetch' : store.offline ? 'Fetching needs the server' : 'Fetch all banks'}
		aria-label={store.anyFetching ? 'Show the fetch' : 'Fetch all banks'}
		use:press
		onclick={() => store.fetchOrShow()}
	>
		<FetchGlyph />
	</button>
</nav>

<style>
	.rail {
		position: sticky;
		top: 0;
		height: 100dvh;
		width: 88px;
		flex: none;
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: 18px;
		padding: 18px 0;
		background: var(--sunken);
		/* A short window: the rail scrolls inside itself. Its items used to spill out of the
		   100dvh box, make the whole document taller than the window, and let the page scroll
		   away under the list (a blank screen with the list cut off). */
		overflow-x: hidden;
		overflow-y: auto;
		overscroll-behavior: contain;
		scrollbar-width: none;
	}
	.rail::-webkit-scrollbar {
		display: none;
	}
	.logo img {
		display: block;
		border-radius: var(--r-md);
	}
	ul {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 6px;
	}
	ul a {
		display: grid;
		justify-items: center;
		gap: 4px;
		text-decoration: none;
		color: var(--dim-2);
		font-size: 12px;
		font-weight: 600;
		padding: 4px 0;
	}
	.pill {
		position: relative;
		width: 56px;
		height: 32px;
		border-radius: var(--r-lg);
		display: grid;
		place-items: center;
		transition: background-color 150ms var(--ease);
	}
	@media (hover: hover) { ul a:hover .pill {
		background: var(--fill-hover);
	} }
	ul a.on {
		color: var(--fg);
	}
	/* The active pill's colour is the glide pill (use:glide) that moves
	   between items; the item itself only takes the text colour. */
	ul a.on .pill {
		color: var(--accent-text);
		transition: color var(--t-mid) var(--ease-out);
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
		top: -4px;
		right: 2px;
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
		box-shadow: 0 0 0 2px var(--sunken);
	}
	.fetch {
		margin-top: auto;
		width: 52px;
		height: 52px;
		border-radius: var(--r-lg);
		background: var(--accent-container);
		color: var(--accent-text);
		display: grid;
		place-items: center;
		transition: transform 150ms var(--ease), background-color 150ms;
	}
	@media (hover: hover) { .fetch:hover:not(:disabled) {
		background: var(--chip-active-hover);
	} }
	.fetch:active:not(:disabled) {
		transform: scale(0.94);
	}
	/* Anticipation: a short wind-back before the spin. */
	.fetch.spin :global(svg) {
		animation:
			windup 160ms var(--ease-in) both,
			spin 900ms linear 160ms infinite;
	}
	@keyframes windup {
		to {
			transform: rotate(-25deg);
		}
	}
	@keyframes spin {
		from {
			transform: rotate(-25deg);
		}
		to {
			transform: rotate(335deg);
		}
	}
	.kbd-hint {
		font-family: var(--mono);
		font-size: 10px;
		color: var(--dim-3);
	}
	.eye {
		width: 44px;
		height: 36px;
		border-radius: var(--r-md);
		display: grid;
		place-items: center;
		color: var(--dim-2);
		background: none;
		border: 0;
		margin-top: auto;
	}
	@media (hover: hover) { .eye:hover {
		background: var(--fill-hover);
	} }
	.eye[aria-pressed='true'] {
		color: var(--accent-text);
	}
	.fetch.ok {
		background: color-mix(in srgb, var(--credit) 22%, var(--surface));
		color: var(--credit);
		transition: background-color var(--t-slow) var(--ease-out), color var(--t-slow) var(--ease-out);
	}
	.badge.late { background: var(--debit); color: var(--on-debit); }
	/* A laptop's window: every item and the fetch button fit without a scroll. */
	@media (max-height: 960px) {
		.rail { gap: 8px; padding: 12px 0 10px; }
		ul { gap: 1px; }
		ul a { gap: 1px; padding: 2px 0; }
		.pill { height: 28px; }
	}
</style>
