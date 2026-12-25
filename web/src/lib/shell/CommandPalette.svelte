<script lang="ts">
	import { flip } from 'svelte/animate';
	import { quintOut } from '#lib/motion.ts';
	// Ctrl+K / ⌘K: jump anywhere, fetch a bank, search transactions, change
	// the theme. The familiar shortcut (Jakob) for the less frequent actions.
	import { goto } from '$app/navigation';
	import { store } from '#lib/store.svelte.ts';
	import { amountsHidden, getPref, setThemeAnimated, toggleAmounts } from '#lib/prefs.ts';
	import Icon from '#lib/ui/Icon.svelte';
	import { SECTIONS, findSettings, settingHref } from '#lib/settings/index.ts';
	import { settings } from '#lib/settings/state.svelte.ts';

	type Cmd = { id: string; label: string; hint: string; run: () => void };

	let open = $state(false);
	let q = $state('');
	let sel = $state(0);
	let input = $state<HTMLInputElement>();
	let dialog = $state<HTMLDialogElement>();

	const base = $derived<Cmd[]>([
		{ id: 'home', label: 'Go to Home', hint: 'page', run: () => goto('/') },
		{ id: 'ins', label: 'Go to Insights', hint: 'page', run: () => goto('/insights') },
		{ id: 'txns', label: 'Go to Transactions', hint: 'page', run: () => goto('/transactions') },
		{ id: 'bills', label: 'Go to Bills', hint: 'page', run: () => goto('/bills') },
		{ id: 'rcpt', label: 'Go to Receipts', hint: 'page', run: () => goto('/receipts') },
		{ id: 'acc', label: 'Go to Accounts', hint: 'page', run: () => goto('/accounts') },
		{ id: 'items', label: 'Go to Items', hint: 'page', run: () => goto('/items') },
		{ id: 'people', label: 'Go to People', hint: 'who owes you', run: () => goto('/people') },
		{ id: 'vehicles', label: 'Go to Vehicles', hint: 'page', run: () => goto('/vehicles') },
		{ id: 'trips', label: 'Go to Trips', hint: 'page', run: () => goto('/trips') },
		{ id: 'act', label: 'Go to Activity', hint: 'page', run: () => goto('/activity') },
		{ id: 'set', label: 'Go to Settings', hint: 'page', run: () => goto('/settings') },
		...(store.cashewTracks ? [] : [{ id: 'review', label: `Start a review run (${store.toReview} rows)`, hint: 'R on Home', run: () => { store.startReview(); goto('/transactions'); } }]),
		{ id: 'review-list', label: `Show the ${store.toReview} rows ${store.cashewTracks ? 'not in Cashew yet' : 'to review'}`, hint: 'transactions', run: () => { store.showReview(); goto('/transactions'); } },
		{ id: 'all', label: 'Fetch all banks', hint: 'fetch', run: () => store.fetchAll() },
		{ id: 'all-old', label: 'Fetch all history of every bank', hint: 'slow, needed once', run: () => store.fetchAll(true) },
		...store.banks
			.filter((b: any) => b.configured && b.installed)
			.map((b: any) => ({ id: 'f-' + b.id, label: `Fetch ${b.label}`, hint: 'fetch', run: () => store.startFetch(b.id) })),
		...store.categories
			.filter((c: any) => c.type === 'expense')
			.map((c: any) => ({ id: 'c-' + c.name, label: `Category: ${c.name}`, hint: 'this month', run: () => { store.showCategory(c.name, store.today.slice(0, 7)); goto('/transactions'); } })),
		{ id: 'hide', label: amountsHidden() ? 'Show amounts' : 'Hide amounts', hint: 'H', run: () => toggleAmounts() },
		{ id: 'theme', label: `Theme: switch to ${getPref('theme') === 'light' ? 'dark' : 'light'}`, hint: 'appearance', run: () => setThemeAnimated(getPref('theme') === 'light' ? 'dark' : 'light') }
	]);
	const list = $derived.by(() => {
		const s = q.trim().toLowerCase();
		const hits = s ? base.filter((c) => c.label.toLowerCase().includes(s)).slice(0, 6) : base.slice(0, 9);
		// "password" or "font": the setting itself.
		for (const x of s.length > 1 ? findSettings(s, settings.sections).slice(0, 4) : []) hits.push({ id: 's-' + x.name, label: x.name, hint: `Settings · ${SECTIONS.find((k) => k.id === x.section)!.name}`, run: () => goto(settingHref(x)) });
		if (s) hits.push({ id: 'search', label: `Search transactions for “${q.trim()}”`, hint: 'search', run: () => { store.clearFilters(); store.setFilterPart('q', q.trim()); goto('/transactions'); } });
		return hits.slice(0, 11);
	});

	// Focus goes back where it was when the palette closes (QA R2-13).
	let back: HTMLElement | null = null;
	function show() {
		back = document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : null;
		if (!settings.me) void settings.loadMe(); // an admin finds more
		q = '';
		sel = 0;
		open = true;
		dialog?.showModal();
		queueMicrotask(() => input?.focus());
	}
	function hide() {
		open = false;
		dialog?.close();
	}
	function run(c: Cmd | undefined) {
		if (!c) return;
		hide();
		c.run();
	}
	function keys(e: KeyboardEvent) {
		if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'k') {
			e.preventDefault();
			open ? hide() : show();
		}
	}
	function listKeys(e: KeyboardEvent) {
		if (e.key === 'ArrowDown') sel = Math.min(list.length - 1, sel + 1);
		else if (e.key === 'ArrowUp') sel = Math.max(0, sel - 1);
		else if (e.key === 'Enter') run(list[sel]);
		else return;
		e.preventDefault();
	}
</script>

<svelte:window onkeydown={keys} />

<dialog bind:this={dialog} onclose={() => {
	open = false;
	if (back?.isConnected) back.focus();
	back = null;
}} aria-label="Command palette">
	<label class="field">
		<Icon name="right" size={16} />
		<input bind:this={input} bind:value={q} oninput={() => (sel = 0)} onkeydown={listKeys} placeholder="Type a page, bank, category or a search" aria-label="Command" />
		<kbd>Esc</kbd>
	</label>
	<ul role="listbox" aria-label="Commands">
		{#each list as c, i (c.id)}
			<li role="option" aria-selected={i === sel} animate:flip={{ duration: 220, easing: quintOut }}>
				<button class:on={i === sel} onpointerenter={() => (sel = i)} onclick={() => run(c)}>
					<span>{c.label}</span><span class="hint">{c.hint}</span>
				</button>
			</li>
		{/each}
	</ul>
</dialog>

<style>
	dialog {
		margin-top: 12vh;
		width: min(560px, calc(100vw - 32px));
		padding: 8px;
		border: 0;
		border-radius: var(--r-lg);
		background: var(--raised);
		color: var(--fg);
		box-shadow: var(--elev);
	}
	dialog[open] {
		animation: in var(--t-mid) var(--ease-settle);
	}
	/* Follow through: a 1% overshoot written into the keyframes. */
	@keyframes in {
		0% {
			opacity: 0;
			transform: translateY(-8px) scale(0.98);
		}
		70% {
			opacity: 1;
			transform: translateY(1px) scale(1.005);
		}
	}
	dialog::backdrop {
		background: var(--scrim);
	}
	.field {
		display: flex;
		align-items: center;
		gap: 8px;
		padding: 0 10px;
		color: var(--dim-2);
		border-bottom: 1px solid var(--sep);
	}
	input {
		flex: 1;
		height: 46px;
		border: 0;
		background: none;
		font-size: 15px;
		color: var(--fg);
	}
	/* The dialog itself is the focus context. */
	input:focus-visible {
		outline: none;
	}
	input::placeholder {
		color: var(--dim-4);
	}
	kbd {
		font-family: var(--mono);
		font-size: 11px;
		padding: 1px 6px;
		border-radius: var(--r-sm);
		border: 1px solid var(--border-normal);
	}
	ul {
		list-style: none;
		margin: 6px 0 0;
		padding: 0;
		display: grid;
		gap: 1px;
	}
	button {
		width: 100%;
		display: flex;
		justify-content: space-between;
		gap: 12px;
		padding: 9px 12px;
		border-radius: var(--r-md);
		font-size: 14px;
		text-align: left;
	}
	button.on {
		background: var(--accent-container);
		color: var(--accent-text);
	}
	.hint {
		font-size: 12px;
		color: var(--dim-3);
	}
	button.on .hint {
		color: inherit;
		opacity: 0.8;
	}
</style>
