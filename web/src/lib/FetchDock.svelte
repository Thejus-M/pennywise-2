<!-- The bank fetch on every page (lib/fetchjob.svelte.ts).
     Laptop: the full view is a panel docked beside the menu (the page moves
     right, so payments stay in view); minimised it is a card at the foot of
     the menu. Phone: the full view is a panel over the lower part of the
     screen; minimised it is a bar above the tabs. It opens by itself when the
     bank waits for a scan, an OTP or a CAPTCHA. -->
<script lang="ts">
	import { onDestroy, onMount } from 'svelte';
	import BankMark, { type Bank } from './BankMark.svelte';
	import OtpInput from './OtpInput.svelte';
	import { message } from './api.ts';
	import { buzz } from './haptics.ts';
	import {
		answerFetch,
		cancelFetch,
		fetchJob,
		finished,
		needsYou,
		resumeFetch,
		stopFetchPolling
	} from './fetchjob.svelte.ts';

	const NAMES: Record<string, string> = { sbi: 'SBI', hdfc: 'HDFC', icici: 'ICICI', axis: 'Axis', indmoney: 'INDmoney' };
	const job = $derived(fetchJob.job);
	const name = $derived(NAMES[fetchJob.bank] ?? 'your bank');
	const running = $derived(!finished(job));
	const last = $derived(job?.progress.at(-1) ?? 'Starting…');

	let now = $state(Date.now());
	let clock: ReturnType<typeof setInterval> | undefined;
	onMount(() => {
		resumeFetch();
		clock = setInterval(() => (now = Date.now()), 1000);
	});
	onDestroy(() => {
		clearInterval(clock);
		stopFetchPolling();
	});
	const qrLeft = $derived.by(() => {
		const at = job?.status === 'qr' ? Date.parse(job.need?.expires_at ?? '') : NaN;
		return Number.isNaN(at) ? null : Math.round((at - now) / 1000);
	});
	const clockText = (s: number) => `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;

	// The live picture of the bank's page: shown small in the panel, big on a tap.
	let showLive = $state(true);
	let big = $state(false);
	const screenSrc = $derived(job?.screen_seq ? `/api/v1/jobs/current/screen?n=${job.screen_seq}` : '');

	let answer = $state('');
	let busy = $state(false);
	// OTP from the clipboard: a new code of the right length is filled in and
	// sent. Browsers allow this only on HTTPS or localhost and may ask once;
	// elsewhere the server's own clipboard watch (PW_OTP_CLIPBOARD) does it.
	let clipBefore: string | null = null;
	async function readClip(): Promise<string | null> {
		try {
			return (await navigator.clipboard?.readText?.())?.replace(/\s/g, '') ?? null;
		} catch {
			return null;
		}
	}
	async function tryClip() {
		if (job?.status !== 'need_otp' || busy) return;
		const want = job.need?.digits ?? 6;
		const clip = await readClip();
		if (clip === null) return;
		if (clipBefore === null) {
			clipBefore = clip; // what was there before the OTP came: not this code
			return;
		}
		if (clip !== clipBefore && new RegExp(`^\\d{${want}}$`).test(clip)) {
			answer = clip;
			clipBefore = clip;
			send();
		}
	}
	$effect(() => {
		if (job?.status !== 'need_otp') {
			clipBefore = null;
			return;
		}
		tryClip();
		const t = setInterval(tryClip, 1500);
		const onFocus = () => tryClip();
		window.addEventListener('focus', onFocus);
		document.addEventListener('visibilitychange', onFocus);
		return () => {
			clearInterval(t);
			window.removeEventListener('focus', onFocus);
			document.removeEventListener('visibilitychange', onFocus);
		};
	});

	async function send(e?: Event) {
		e?.preventDefault();
		if (busy || !answer.trim()) return;
		busy = true;
		fetchJob.error = '';
		try {
			await answerFetch(answer);
			answer = '';
		} catch (err) {
			fetchJob.error = message(err);
			buzz('warn');
		}
		busy = false;
	}
	async function cancel() {
		try {
			await cancelFetch();
		} catch (err) {
			fetchJob.error = message(err);
		}
	}
	const minimise = () => ((fetchJob.view = 'mini'), buzz('tap'));
	const close = () => (fetchJob.view = 'hidden');
	const open = () => ((fetchJob.view = 'full'), buzz('tap'));

	// The page beside the docked panel moves right (laptop only, in CSS).
	$effect(() => {
		const docked = !!job && fetchJob.view === 'full';
		const mini = !!job && fetchJob.view === 'mini';
		document.documentElement.classList.toggle('fetch-docked', docked);
		document.documentElement.classList.toggle('fetch-mini', mini);
		return () => document.documentElement.classList.remove('fetch-docked', 'fetch-mini');
	});
</script>

{#if job && fetchJob.view === 'mini'}
	<button class="mini" class:attn={needsYou(job)} class:bad={job.status === 'failed'} onclick={open} aria-label={`Fetch from ${name}: open`}>
		<BankMark bank={fetchJob.bank as Bank} size={18} />
		<span class="mtext">
			<b>{name}</b>
			<span>
				{#if job.status === 'qr'}Scan the code{:else if job.status === 'need_otp'}Type the OTP{:else if job.status === 'need_input'}Your answer is needed{:else if job.status === 'done' && job.result}{job.result.added}
					new payments{:else if job.status === 'failed'}Stopped{:else if job.status === 'cancelled'}Cancelled{:else}{last}{/if}
			</span>
		</span>
		{#if screenSrc && running}<span class="thumb" role="presentation" onclick={(e) => (e.stopPropagation(), (big = true))}><img src={screenSrc} alt="" /></span>{/if}
		{#if running}<span class="spin" aria-hidden="true"></span>{:else}<span class="x" role="presentation" onclick={(e) => (e.stopPropagation(), close())}>×</span>{/if}
	</button>
{/if}

{#if big && screenSrc}
	<div class="live-big" role="dialog" aria-label={`${name} page, live`} tabindex="-1" onclick={() => (big = false)} onkeydown={(e) => e.key === 'Escape' && (big = false)}>
		<img src={screenSrc} alt={`${name} page, as the fetcher sees it`} />
		<p>Tap anywhere to close. This picture is only on your screen; Pennywise keeps none of it.</p>
	</div>
{/if}

{#if job && fetchJob.view === 'full'}
	<section class="dock" aria-label={`Fetch from ${name}`}>
		<header>
			<BankMark bank={fetchJob.bank as Bank} size={22} />
			<h2>Fetch from {name}</h2>
			<button class="icon" onclick={minimise} aria-label="Minimise" title="Minimise">
				<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 12h14" /></svg>
			</button>
			{#if !running}
				<button class="icon" onclick={close} aria-label="Close" title="Close">
					<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
				</button>
			{/if}
		</header>
		<div class="body">
			{#if running && job.status !== 'qr'}<p class="now">{last}</p>{/if}
			{#if job.status === 'qr' && job.need?.png_b64}
				<div class="qr" role="group" aria-label="Login QR code">
					<p class="ask">Open the {name} app and scan this code</p>
					{#key job.need.png_b64}
						<div class="qr-tile">
							<img alt={`Login QR code for ${name}`} src={`data:image/png;base64,${job.need.png_b64}`} />
						</div>
					{/key}
					<p class="muted small num" aria-live="polite">
						{#if qrLeft === null}Waiting for the scan…{:else if qrLeft > 0}The code changes in {clockText(qrLeft)}{:else}Waiting
							for a new code…{/if}
					</p>
					<p class="phone-note small">A phone cannot scan its own screen. Open Pennywise on a computer to scan.</p>
				</div>
			{/if}
			{#if job.status === 'need_otp' || job.status === 'need_input'}
				<form class="stack" onsubmit={send}>
					{#if job.status === 'need_otp'}
						<p class="ask">Type the OTP {name} sent to your phone</p>
						<OtpInput bind:value={answer} digits={job.need?.digits ?? 6} label={`OTP from ${name}`} onfull={() => send()} />
						{#if job.need?.hint}<p class="muted small">{job.need.hint}</p>{/if}
					{:else if job.need?.kind === 'oauth'}
						<p class="ask">Sign in to {name}</p>
						{#if job.need.url}
							<a class="button" href={job.need.url} target="_blank" rel="noopener noreferrer">Open the sign-in page</a>
						{/if}
						<p class="muted small">
							{job.need.prompt ??
								'Sign in there. Your browser then opens a page that does not load. Copy that page’s address and paste it here.'}
						</p>
						<label>
							Address of the page after sign-in
							<input bind:value={answer} type="url" autocomplete="off" autocapitalize="off" maxlength="4000" required />
						</label>
					{:else}
						{#if job.need?.png_b64}
							<img class="captcha" alt="The code to type" src={`data:image/png;base64,${job.need.png_b64}`} />
						{/if}
						<label>
							{job.need?.prompt ?? 'Type the code in the picture'}
							<input bind:value={answer} autocomplete="off" autocapitalize="off" maxlength="100" required />
						</label>
					{/if}
					<button class="primary" type="submit" disabled={busy || !answer.trim()}>{busy ? 'Sending…' : 'Send'}</button>
				</form>
			{/if}
			{#if job.status === 'done' && job.result}
				<div class="ok" role="status">
					{job.result.added} new payments, {job.result.matched} already saved{#if job.result.held}, {job.result.held}
						need a look{/if}.
				</div>
				{#each job.warnings ?? [] as w (w)}<div class="error" role="alert">{w}</div>{/each}
			{:else if job.status === 'failed' || job.status === 'cancelled'}
				<div class="error" role="alert">{job.error ?? 'The fetch stopped.'}</div>
			{/if}
			{#if fetchJob.error}<div class="error" role="alert">{fetchJob.error}</div>{/if}
			{#if screenSrc && running}
				<section class="live">
					<button class="live-head" onclick={() => (showLive = !showLive)} aria-expanded={showLive}>
						<span class="dot" aria-hidden="true"></span>
						<span>The bank's page, live</span>
						<span class="muted small">{showLive ? 'Hide' : 'Show'}</span>
					</button>
					{#if showLive}
						<button class="live-frame" onclick={() => (big = true)} aria-label="Show the bank's page bigger">
							<img src={screenSrc} alt={`${name} page, as the fetcher sees it`} />
						</button>
					{/if}
				</section>
			{/if}
			<details class="steps" open={!needsYou(job)}>
				<summary class="muted small">Steps ({job.progress.length})</summary>
				<ol class="progress muted small" aria-live="polite">
					{#each job.progress as p, i (i)}<li>{p}</li>{/each}
				</ol>
			</details>
		</div>
		<footer>
			{#if running}
				<button onclick={minimise}>Minimise</button>
				<button class="danger" onclick={cancel}>Cancel</button>
			{:else}<button onclick={close}>Close</button>{/if}
		</footer>
	</section>
{/if}

<style>
	/* ---- full view: phone, a panel over the lower part of the screen ---- */
	.dock {
		position: fixed;
		left: 0;
		right: 0;
		bottom: 0;
		z-index: 20;
		max-height: 88dvh;
		display: flex;
		flex-direction: column;
		background: var(--surface);
		border-top: 1px solid var(--line);
		border-radius: 18px 18px 0 0;
		box-shadow: 0 -12px 40px rgb(0 0 0 / 0.45);
		animation: rise var(--t-mid, 0.22s) var(--ease-out, ease-out);
	}
	@keyframes rise {
		from {
			transform: translateY(24px);
			opacity: 0;
		}
	}
	header {
		display: flex;
		align-items: center;
		gap: var(--s-2);
		padding: var(--s-3) var(--s-3) var(--s-2) var(--s-4);
		border-bottom: 1px solid var(--line);
	}
	header h2 {
		flex: 1;
		margin: 0;
		font-size: var(--t-md, 18px);
	}
	.icon {
		width: 40px;
		height: 40px;
		padding: 0;
		display: grid;
		place-items: center;
		background: transparent;
		border-radius: 10px;
	}
	.icon svg {
		width: 20px;
		height: 20px;
		fill: none;
		stroke: currentColor;
		stroke-width: 2;
		stroke-linecap: round;
	}
	.body {
		overflow-y: auto;
		padding: var(--s-4);
		display: grid;
		gap: var(--s-3);
		overscroll-behavior: contain;
	}
	footer {
		display: flex;
		gap: var(--s-2);
		justify-content: flex-end;
		padding: var(--s-3) var(--s-4) calc(var(--s-3) + env(safe-area-inset-bottom));
		border-top: 1px solid var(--line);
	}
	.now {
		margin: 0;
		font-weight: 600;
	}
	.ask {
		margin: 0;
		font-weight: 700;
		text-align: center;
	}
	.qr {
		display: grid;
		justify-items: center;
		gap: var(--s-3);
		text-align: center;
	}
	/* The widget's tile: the code is redrawn to sit on exactly this colour. */
	.qr-tile {
		background: #0b1628;
		padding: var(--s-2);
		border-radius: 18px;
		line-height: 0;
		box-shadow: 0 0 0 1px rgb(255 255 255 / 0.06);
	}
	.qr-tile img {
		display: block;
		width: min(68vw, 280px);
		height: auto;
		aspect-ratio: 1;
		border-radius: 12px;
	}
	.captcha {
		image-rendering: pixelated;
		background: white;
		border-radius: var(--radius-sm);
		max-width: 100%;
	}
	.steps summary {
		cursor: pointer;
	}
	.progress {
		margin: var(--s-2) 0 0;
		padding-left: 1.4em;
	}
	.phone-note {
		margin: 0;
		color: var(--warn);
		max-width: 34ch;
	}
	a.button {
		align-self: start;
	}

	.live {
		display: grid;
		gap: var(--s-2);
	}
	.live-head {
		display: flex;
		align-items: center;
		gap: var(--s-2);
		padding: 0;
		min-height: 32px;
		background: none;
		font-weight: 600;
		justify-content: flex-start;
	}
	.live-head span:nth-child(2) {
		flex: 1;
		text-align: left;
	}
	.dot {
		width: 8px;
		height: 8px;
		border-radius: 50%;
		background: #e5484d;
		box-shadow: 0 0 0 3px rgb(229 72 77 / 0.25);
		animation: blink 1.6s ease-in-out infinite;
	}
	@keyframes blink {
		50% {
			opacity: 0.35;
		}
	}
	.live-frame {
		padding: 0;
		background: #000;
		border-radius: 10px;
		overflow: hidden;
		line-height: 0;
		border: 1px solid var(--line);
		cursor: zoom-in;
	}
	.live-frame img {
		width: 100%;
		height: auto;
		display: block;
	}
	.live-big {
		position: fixed;
		inset: 0;
		z-index: 40;
		background: rgb(0 0 0 / 0.88);
		display: grid;
		place-items: center;
		align-content: center;
		gap: var(--s-3);
		padding: var(--s-4);
		cursor: zoom-out;
	}
	.live-big img {
		max-width: min(100%, 1100px);
		max-height: 82dvh;
		border-radius: 10px;
	}
	.live-big p {
		margin: 0;
		color: #ccc;
		font-size: var(--t-sm);
		text-align: center;
	}

	/* ---- minimised: phone, a bar above the tabs ---- */
	.mini {
		position: fixed;
		left: var(--s-3);
		right: var(--s-3);
		bottom: calc(72px + env(safe-area-inset-bottom));
		z-index: 19;
		display: flex;
		align-items: center;
		gap: var(--s-3);
		min-height: 56px;
		padding: var(--s-2) var(--s-3);
		text-align: left;
		background: var(--surface);
		border: 1px solid var(--line);
		border-radius: 16px;
		box-shadow: 0 8px 28px rgb(0 0 0 / 0.4);
	}
	.mini.attn {
		border-color: var(--accent);
		box-shadow:
			0 0 0 3px rgb(var(--accent-rgb) / 0.25),
			0 8px 28px rgb(0 0 0 / 0.4);
	}
	.thumb {
		display: none;
		width: 64px;
		height: 40px;
		border-radius: 6px;
		overflow: hidden;
		background: #000;
		flex: none;
		cursor: zoom-in;
	}
	.thumb img {
		width: 100%;
		height: 100%;
		object-fit: cover;
		object-position: top;
	}
	@media (min-width: 900px) {
		.thumb {
			display: block;
		}
	}
	.mini.bad {
		border-color: var(--danger, #e66);
	}
	.mtext {
		flex: 1;
		min-width: 0;
		display: grid;
		line-height: 1.25;
	}
	.mtext span {
		color: var(--muted);
		font-size: var(--t-sm);
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.mini.attn .mtext span {
		color: var(--accent-ink);
		font-weight: 600;
	}
	.spin {
		width: 18px;
		height: 18px;
		border-radius: 50%;
		border: 2px solid var(--line);
		border-top-color: var(--accent);
		animation: turn 0.9s linear infinite;
	}
	@keyframes turn {
		to {
			transform: rotate(1turn);
		}
	}
	.x {
		font-size: 22px;
		line-height: 1;
		padding: 4px 8px;
		color: var(--muted);
	}
	@media (prefers-reduced-motion: reduce) {
		.dock,
		.dot,
		.spin {
			animation: none;
		}
	}

	/* The bar must not hide the last rows of a page. */
	:global(html.fetch-mini main.with-tabs) {
		padding-bottom: calc(150px + env(safe-area-inset-bottom));
	}

	/* ---- laptop: docked beside the menu; minimised in the menu's foot ---- */
	@media (min-width: 900px) {
		.dock {
			top: 0;
			bottom: 0;
			left: 232px;
			right: auto;
			width: 380px;
			max-height: none;
			border-top: 0;
			border-right: 1px solid var(--line);
			border-radius: 0;
			box-shadow: 12px 0 40px rgb(0 0 0 / 0.25);
			animation-name: slide;
		}
		@keyframes slide {
			from {
				transform: translateX(-24px);
				opacity: 0;
			}
		}
		.phone-note {
			display: none;
		}
		.qr-tile img {
			width: 300px;
		}
		.mini {
			left: var(--s-3);
			right: auto;
			bottom: var(--s-4);
			width: calc(232px - 2 * var(--s-3));
			z-index: 7;
		}
		:global(html.fetch-mini main.with-tabs) {
			padding-bottom: var(--s-8);
		}
		:global(html.fetch-docked main.with-tabs),
		:global(html.fetch-docked main.home) {
			margin-left: calc(232px + 380px);
		}
	}
</style>
