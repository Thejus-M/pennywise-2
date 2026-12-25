<script lang="ts">
	// The fetches, on every page: one floating card with a row for each bank. It opens to the steps, the
	// live picture and the buttons, and closes to one line. A question of the bank opens LoginDialog.
	import { slide } from 'svelte/transition';
	import { onDestroy } from 'svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import Button from '#lib/ui/Button.svelte';
	import Icon from '#lib/ui/Icon.svelte';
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
		const ro = new ResizeObserver(() => el.style.setProperty('--dock-h', Math.min(node.offsetHeight, 88) + 8 + 'px'));
		ro.observe(node);
		return { destroy: () => (ro.disconnect(), el.style.removeProperty('--dock-h')) };
	}
</script>

{#if shown}
	<section class="dock" class:wide={store.wide} aria-label="Bank fetch" use:room transition:rise={{ y: 24, scale: 0.98, duration: 280 }}>
		<div class="top">
			<button type="button" class="sum" aria-expanded={store.dockOpen} onclick={() => (store.dockOpen = !store.dockOpen)} use:press>
				<span class="marks" aria-hidden="true">
					{#each rows.slice(0, 4) as f (f.bank)}<span class="mk" class:off={f.stage === 'waiting'} class:bad={f.stage === 'error'}><BankMark bank={bankOf(f.bank)?.txdb ?? ''} size={16} /></span>{/each}
				</span>
				<span class="tt"><b role="status" aria-live="polite">{title.head}</b>{#if title.sub}<span class="sub">{title.sub}</span>{/if}</span>
				<span class="chev" class:up={!store.dockOpen}><Icon name="down" size={18} /></span>
			</button>
			{#if !running}<button type="button" class="x" aria-label="Close" onclick={() => (store.dockShut = round)} use:press><Icon name="close" size={16} /></button>{/if}
		</div>
		{#if store.dockOpen}
			<div class="open" transition:slide={dur()}>
				<ul>
					{#each rows as f (f.bank)}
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
									<Button small kind="tonal" label="Try {label(f)} again" disabled={store.offline} onclick={() => store.startFetch(f.bank)}>Try again</Button>
								{:else if f.stage === 'done'}
									{#if f.result?.added}<span class="new num">+{f.result.added}</span>{:else}<span class="ok"><Icon name="check" size={18} /></span>{/if}
								{:else if f.stage !== 'cancelled'}
									{#if f.screen}<Button small kind="quiet" pressed={watching === f.bank} label="Watch the page of {label(f)}" onclick={() => (watching = watching === f.bank ? '' : f.bank)}>{watching === f.bank ? 'Hide' : 'Watch'}</Button>{/if}
									{#if f.stage !== 'saving'}<Button small kind="quiet" disabled={f.message === 'Stopping…'} label="Stop {label(f)}" onclick={() => store.cancelFetch(f.bank)}>Stop</Button>{/if}
								{/if}
							</div>
							{#if watching === f.bank && f.screen && !over(f)}
								<!-- What the fetcher's browser shows now (only while this fetch runs). -->
								<img class="live" transition:slide={dur()} src="/api/v1/jobs/{f.job}/screen?n={f.screen}" alt="The page of {label(f)}, as the fetch sees it" />
							{/if}
						</li>
					{/each}
				</ul>
				{#if running && rows.length > 1}
					<div class="foot"><span class="sub">You can go on. The fetch works alone{rows.some((f) => f.stage === 'waiting') ? ', and asks for one login at a time' : ''}.</span><Button small kind="quiet" onclick={() => store.cancelFetch()}>Stop all</Button></div>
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
		position: fixed; z-index: var(--z-tabbar); left: 8px; right: 8px; bottom: calc(var(--tabbar-h, 65px) + 8px);
		display: flex; flex-direction: column; overflow: hidden; max-height: min(70dvh, 560px);
		border: 1px solid var(--border-normal); border-radius: var(--r-xl); background: var(--raised); color: var(--fg); box-shadow: var(--elev);
	}
	.dock.wide { left: auto; right: 24px; bottom: 24px; width: 420px; }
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
	.x { flex: none; display: grid; place-items: center; width: 44px; height: 44px; margin-right: 6px; border-radius: var(--r-md); color: var(--dim-2); }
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
	.live { grid-column: 1 / -1; display: block; width: 100%; max-height: 240px; margin-top: 10px; object-fit: contain; object-position: top; border: 1px solid var(--sep); border-radius: var(--r-md); background: #fff; }
	.foot { display: flex; align-items: center; justify-content: space-between; gap: 12px; padding: 8px 14px 12px; border-top: 1px solid var(--sep); }
	.bar { flex: none; height: 3px; background: var(--chip-hover); }
	.bar i { display: block; height: 100%; background: var(--accent); transform-origin: left; transition: transform 500ms var(--ease-out); }
	@media (prefers-reduced-motion: reduce) { .st.now i::after { width: 100%; animation: none; } .bar i, .chev { transition: none; } }
</style>
