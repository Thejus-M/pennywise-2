<script lang="ts">
	// The fetches, on every page: one floating card with a row for each bank. It opens to the steps, the
	// live picture and the buttons, and closes to one line. A question of the bank opens LoginDialog.
	import { slide } from 'svelte/transition';
	import { onDestroy } from 'svelte';
	import { goto } from '$app/navigation';
	import BankMark from '#lib/ui/BankMark.svelte';
	import Button from '#lib/ui/Button.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Tip from '#lib/ui/Tip.svelte';
	import { press, quintOut, reduced, rise } from '#lib/motion.ts';
	import type { Fetching } from '#lib/p2/bridge.ts';
	import { store } from '#lib/store.svelte.ts';
	import { needsYou, over, roundTitle, rowLine, stepOf, STEPS } from './fetch-words.ts';

	const rows = $derived(store.fetches);
	const round = $derived(rows.map((f) => f.job).join());
	const running = $derived(store.anyFetching);
	const shown = $derived(rows.length > 0 && store.dockShut !== round);
	const bankOf = (id: string) => store.banks.find((b) => b.id === id);
	const label = (f: Fetching) => store.bankLabel(f.bank);
	const title = $derived(roundTitle(rows, label));
	const failed = $derived(rows.filter((f) => f.stage === 'error').map((f) => f.bank));
	const part = $derived(rows.reduce((n, f) => n + (over(f) ? STEPS.length : stepOf(f)), 0) / Math.max(1, rows.length * STEPS.length));
	const dur = () => ({ duration: reduced() ? 0 : 260, easing: quintOut });
	let watching = $state('');
	// The whole screen: every bank at once with its live page. A tap on one page shows it alone.
	let full = $state(false);
	let solo = $state('');
	const cards = $derived(full && solo && rows.some((f) => f.bank === solo) ? rows.filter((f) => f.bank === solo) : rows);
	function setFull(on: boolean, bank = '') {
		full = on;
		solo = on ? bank : '';
		if (on) store.dockOpen = true;
	}
	const live = (f: Fetching) => !!f.screen && !over(f) && (full || watching === f.bank);
	// A new round starts small; the closed card is never full.
	$effect(() => {
		if (!shown || !store.dockOpen) setFull(false);
	});
	function onkey(e: KeyboardEvent) {
		if (e.key !== 'Escape' || !full || document.querySelector('dialog[open]')) return;
		e.preventDefault();
		e.stopPropagation();
		if (solo && rows.length > 1) solo = '';
		else setFull(false);
	}

	// All went well and the card is closed to one line: it leaves by itself.
	let leave: ReturnType<typeof setTimeout> | undefined;
	$effect(() => {
		clearTimeout(leave);
		const key = round;
		if (shown && !running && !failed.length && !store.dockOpen) leave = setTimeout(() => (store.dockShut = key), 12_000);
	});
	onDestroy(() => clearTimeout(leave));

	// The room it takes over the tab bar, for the page, the toasts and the status line.
	function room(node: HTMLElement) {
		const el = document.documentElement;
		// The bill that is read (BillDock) stands on top of it: -a and -b add up in tokens.css.
		// --dock-h: closed to its line, for what floats over it. --dock-all: all of it, so a page scrolls past the open card.
		const ro = new ResizeObserver(() => {
			if (node.classList.contains('full')) return; // it lies over the page and takes no room from it
			el.style.setProperty('--dock-a', Math.min(node.offsetHeight, 88) + 8 + 'px');
			el.style.setProperty('--dock-all-a', node.offsetHeight + 8 + 'px');
		});
		ro.observe(node);
		return { destroy: () => (ro.disconnect(), el.style.removeProperty('--dock-a'), el.style.removeProperty('--dock-all-a')) };
	}
</script>

<svelte:window onkeydowncapture={onkey} />

{#if shown}
	<section class="dock" class:wide={store.wide} class:full class:one={full && cards.length === 1} aria-label="Bank fetch" use:room transition:rise={{ y: 24, scale: 0.98, duration: 280 }}>
		<div class="top">
			<button type="button" class="sum" aria-expanded={store.dockOpen} onclick={() => (store.dockOpen = !store.dockOpen)} use:press>
				<span class="marks" aria-hidden="true">
					{#each rows.slice(0, 4) as f (f.bank)}<span class="mk" class:off={f.stage === 'waiting'} class:bad={f.stage === 'error'}><BankMark bank={bankOf(f.bank)?.txdb ?? ''} size={16} /></span>{/each}
				</span>
				<span class="tt"><b role="status" aria-live="polite">{title.head}</b>{#if title.sub}<span class="sub">{title.sub}</span>{/if}</span>
				<span class="chev" class:up={!store.dockOpen}><Icon name="down" size={18} /></span>
			</button>
			{#if store.dockOpen}<button type="button" class="fs" aria-label={full ? 'Make the fetch small' : 'Show the fetch on the full screen'} title={full ? 'Small (Esc)' : 'Full screen'} onclick={() => setFull(!full)} use:press><Icon name={full ? 'shrink' : 'expand'} size={18} /></button>{/if}
			{#if !running}<button type="button" class="x" aria-label="Close" onclick={() => (store.dockShut = round)} use:press><Icon name="close" size={16} /></button>{/if}
		</div>
		{#if store.dockOpen}
			<div class="open" transition:slide={dur()}>
				<ul>
					{#each cards as f (f.bank)}
						{@const at = stepOf(f)}
						<li class:ask={needsYou(f)} class:wait={f.stage === 'waiting'}>
							<span class="logo"><BankMark bank={bankOf(f.bank)?.txdb ?? ''} size={20} /></span>
							<div class="mid">
								<b>{label(f)}</b>
								<span class="msg" class:bad={f.stage === 'error'}>{rowLine(f)}</span>
								{#if !over(f)}
									<span class="steps" role="img" aria-label="Step {Math.min(at + 1, STEPS.length)} of {STEPS.length}: {STEPS[Math.min(at, STEPS.length - 1)]}">
										{#each STEPS as s, i (s)}<span class="st" class:done={i < at} class:now={i === at && f.stage !== 'waiting'}><i></i>{s}</span>{/each}
									</span>
								{/if}
								{#each f.stage === 'done' ? f.warnings : [] as w (w)}<span class="msg warn">{w}</span>{/each}
							</div>
							<div class="act">
								{#if f.stage === 'error'}
									<Button small kind="quiet" label="See the page of {label(f)}" onclick={() => { setFull(false); store.dockOpen = false; void goto(`/settings/records?bank=${encodeURIComponent(f.bank)}`); }}>See the page</Button>
									<Button small kind="tonal" label="Try {label(f)} again" disabled={store.offline} onclick={() => store.startFetch(f.bank)}>Try again</Button>
								{:else if f.stage === 'done'}
									{#if f.result?.added}<span class="new num">+{f.result.added}</span>{:else}<span class="ok"><Icon name="check" size={18} /></span>{/if}
								{:else if f.stage !== 'cancelled'}
									{#if f.screen && !full}<Button small kind="quiet" pressed={watching === f.bank} label="Watch the page of {label(f)}" onclick={() => (watching = watching === f.bank ? '' : f.bank)}>{watching === f.bank ? 'Hide' : 'Watch'}</Button>{/if}
									{#if f.stage !== 'saving'}<Button small kind="quiet" disabled={f.message === 'Stopping…'} label="Stop {label(f)}" onclick={() => store.cancelFetch(f.bank)}>Stop</Button>{/if}
								{/if}
							</div>
							{#if live(f)}
								<!-- What the fetcher's browser shows now (only while this fetch runs). -->
								<button type="button" class="live" aria-label={full && solo && rows.length > 1 ? 'Show all banks' : full ? `Show only ${label(f)}` : `Show ${label(f)} on the full screen`} disabled={full && rows.length === 1} onclick={() => (full ? (solo = solo ? '' : f.bank) : setFull(true, rows.length > 1 ? f.bank : ''))} transition:slide={dur()}><img src="/api/v1/jobs/{f.job}/screen?n={f.screen}" alt="The page of {label(f)}, as the fetch sees it" /></button>
							{:else if full && !over(f)}
								<span class="live none">{f.stage === 'waiting' ? 'The page shows here when it starts.' : 'No picture of the page yet. Login pages can stay hidden.'}</span>
							{/if}
						</li>
					{/each}
				</ul>
				{#if running}<Tip />{/if}
				{#if running && rows.length > 1}
					<div class="foot"><span class="sub">You can go on. The fetch works alone.</span><Button small kind="quiet" onclick={() => store.cancelFetch()}>Stop all</Button></div>
				{:else if !running && failed.length > 1}
					<div class="foot"><span class="sub">{failed.length} banks did not finish.</span><Button small onclick={() => store.startFetch(failed)}>Try them again</Button></div>
				{/if}
			</div>
		{/if}
		{#if running}<span class="bar" aria-hidden="true"><i style="transform: scaleX({Math.max(0.04, part)})"></i></span>{/if}
	</section>
{/if}

<style>
	.dock {
		/* Over the page, under the More menu and every sheet: a fetch never hides what the user opens. */
		position: fixed; z-index: var(--z-dock); left: 8px; right: 8px; bottom: calc(var(--tabbar-h, 65px) + 8px);
		display: flex; flex-direction: column; overflow: hidden; max-height: min(70dvh, 560px);
		border: 1px solid var(--border-normal); border-radius: var(--r-xl); background: var(--raised); color: var(--fg); box-shadow: var(--elev);
	}
	.dock.wide:not(.full) { left: auto; right: 24px; bottom: 24px; width: 420px; }
	.top { display: flex; align-items: center; flex: none; }
	.sum { display: flex; align-items: center; gap: 12px; flex: 1; min-width: 0; min-height: 60px; padding: 8px 14px; text-align: left; }
	.marks { display: flex; flex: none; }
	.mk { display: grid; place-items: center; width: 30px; height: 30px; border-radius: 50%; background: var(--surface); box-shadow: 0 0 0 2px var(--raised); }
	.mk + .mk { margin-left: -8px; }
	.mk.off { opacity: 0.55; }
	.mk.bad { box-shadow: 0 0 0 2px var(--debit); }
	.tt { display: grid; flex: 1; min-width: 0; gap: 1px; }
	.tt b { font-size: 15px; line-height: 1.3; }
	.sub { color: var(--dim-2); font-size: 13px; line-height: 1.35; }
	.chev { flex: none; display: grid; color: var(--dim-2); transition: rotate 200ms var(--ease-out); }
	.chev.up { rotate: 180deg; }
	.x, .fs { flex: none; display: grid; place-items: center; width: 44px; height: 44px; margin-right: 6px; border-radius: var(--r-md); color: var(--dim-2); }
	.open { overflow-y: auto; overscroll-behavior: contain; scrollbar-width: thin; }
	ul { margin: 0; padding: 0; list-style: none; }
	li { display: grid; grid-template-columns: 40px minmax(0, 1fr) auto; gap: 0 12px; align-items: start; padding: 12px 14px; border-top: 1px solid var(--sep); }
	li.ask { background: var(--accent-container); }
	li.wait .logo { opacity: 0.55; }
	.logo { display: grid; place-items: center; width: 40px; height: 40px; border-radius: var(--r-md); background: var(--surface); }
	.mid { display: grid; gap: 2px; min-width: 0; }
	.mid b { font-size: 15px; }
	.msg { color: var(--dim-1); font-size: 13px; line-height: 1.4; overflow-wrap: anywhere; display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; line-clamp: 3; overflow: hidden; }
	.ask .msg { color: var(--accent-text); font-weight: 600; }
	.bad { color: var(--debit); }
	.warn { color: var(--pending); }
	.steps { display: grid; grid-template-columns: repeat(3, 1fr); gap: 6px; margin-top: 8px; }
	.st { display: grid; gap: 4px; color: var(--dim-2); font-size: 11px; font-weight: 600; white-space: nowrap; }
	.st i { position: relative; display: block; height: 4px; overflow: hidden; border-radius: 2px; background: var(--chip-hover); }
	.st.done i { background: var(--credit); }
	.st.now { color: var(--fg); }
	.st.now i::after { content: ''; position: absolute; inset: 0; width: 45%; border-radius: 2px; background: var(--accent); animation: go 1.3s var(--ease) infinite; }
	@keyframes go { from { transform: translateX(-110%); } to { transform: translateX(240%); } }
	@media (max-width: 379px) { li { grid-template-columns: 32px minmax(0, 1fr) auto; gap: 0 8px; } .logo { width: 32px; height: 32px; } .steps { margin-right: -64px; } .marks .mk:nth-child(n + 4) { display: none; } }
	.act { display: flex; align-items: center; gap: 2px; min-height: 40px; }
	.new { color: var(--credit); font-size: 17px; font-weight: 700; }
	.ok { display: grid; color: var(--credit); }
	.live { grid-column: 1 / -1; display: block; width: 100%; margin-top: 10px; padding: 0; overflow: hidden; border: 1px solid var(--sep); border-radius: var(--r-md); }
	button.live { background: #fff; cursor: zoom-in; }
	button.live:disabled { cursor: default; opacity: 1; }
	.live img { display: block; width: 100%; max-height: 240px; object-fit: contain; object-position: top; }
	.live.none { display: grid; place-items: center; aspect-ratio: 1366 / 900; padding: 16px; color: var(--dim-2); font-size: 13px; text-align: center; }
	/* The whole screen: a card for each bank, side by side as far as the width goes. */
	.dock.full { inset: 0; z-index: var(--z-full); width: auto; max-height: none; border: 0; border-radius: 0; padding-top: env(safe-area-inset-top); padding-bottom: env(safe-area-inset-bottom); }
	.full .top { padding-inline: 8px; border-bottom: 1px solid var(--sep); }
	.full .open { flex: 1; }
	.full ul { display: grid; grid-template-columns: repeat(auto-fit, minmax(min(100%, 440px), 1fr)); gap: 16px; align-items: start; padding: 16px; }
	.full li { border: 1px solid var(--sep); border-radius: var(--r-xl); background: var(--surface); }
	.full .logo { background: var(--raised); }
	.full .live img { max-height: none; }
	.full .chev { display: none; }
	.full.one ul { justify-items: center; }
	.full.one li { width: min(100%, calc((100dvh - 230px) * 1.518)); min-width: min(100%, 440px); }
	.full.one button.live:not(:disabled) { cursor: zoom-out; }
	/* A phone held upright: one bank's page is the main thing, turned to fill the screen like a video;
	   its name, steps and buttons stand below it as the caption. */
	@media (max-width: 700px) and (orientation: portrait) {
		.full.one ul { padding: 8px; }
		.full.one li { width: 100%; min-width: 0; display: flex; flex-direction: column; }
		.full.one .live { order: -1; margin: 0 0 10px; height: calc(100dvh - 250px - env(safe-area-inset-top) - env(safe-area-inset-bottom)); container-type: size; position: relative; }
		.full.one .live img { position: absolute; top: 50%; left: 50%; width: 100cqh; height: 100cqw; max-height: none; object-fit: contain; transform: translate(-50%, -50%) rotate(90deg); }
		.full.one .live.none { aspect-ratio: auto; }
		.full.one li > .logo { display: none; }
		.full.one .mid, .full.one .act { padding-inline: 6px; }
	}
	.foot { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 14px 12px; border-top: 1px solid var(--sep); }
	.bar { flex: none; height: 3px; background: var(--chip-hover); }
	.bar i { display: block; height: 100%; background: var(--accent); transform-origin: left; transition: transform 500ms var(--ease-out); }
	@media (prefers-reduced-motion: reduce) { .st.now i::after { width: 100%; animation: none; } .bar i, .chev { transition: none; } }
</style>
