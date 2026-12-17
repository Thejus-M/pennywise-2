<script lang="ts">
	// The bank asks for a QR scan or a one-time code during a fetch. This
	// takes focus until the step is done or cancelled.
	import { store } from '#lib/store.svelte.ts';
	import { codeFrom, type Ask } from './ask.ts';
	import BankMark from '#lib/ui/BankMark.svelte';

	const runBank = $derived(store.banks.find((b) => b.id === store.running));
	const status = $derived(store.running ? store.fetchStatus[store.running] : null);
	const needsOtp = $derived(status?.stage === 'otp-needed');
	const qrStamp = $derived(status?.stage === 'qr-ready' ? status.updated || '1' : '');
	const cardStep = $derived(status?.stage === 'card-step');
	const open = $derived(!!runBank && (needsOtp || !!qrStamp || cardStep));

	let dialog = $state<HTMLDialogElement>();
	$effect(() => {
		if (!dialog) return;
		if (open && !dialog.open) dialog.showModal();
		if (!open && dialog.open) dialog.close();
	});

	// What the bank asks for now. A new number is a new question: only then
	// is the box cleared, so the typed code stays in view while it is checked.
	const ask = $derived<Ask | null>(needsOtp ? (status?.ask ?? null) : null);
	const len = $derived(ask?.digits ?? 6);
	let value = $state('');
	let sent = $state(false);
	let focused = $state(false);
	let box = $state<HTMLInputElement>();
	let seen = '';
	$effect(() => {
		const key = ask ? `${store.running}|${ask.n}|${ask.kind}` : '';
		if (!key || key === seen) return;
		seen = key;
		value = '';
		sent = false;
		queueMicrotask(() => box?.focus());
	});

	function typed(e: Event) {
		const el = e.currentTarget as HTMLInputElement;
		value = ask?.kind === 'otp' ? codeFrom(el.value, len) : el.value;
		el.value = value; // the box itself must never keep more than the code
		if (ask?.kind === 'otp' && value.length === len) send();
	}
	function pasted(e: ClipboardEvent) {
		if (ask?.kind !== 'otp') return;
		e.preventDefault();
		value = codeFrom(e.clipboardData?.getData('text') ?? '', len);
		if (value.length === len) send();
	}
	async function send(text = value) {
		const v = text.trim();
		if (!v || sent || (ask?.kind === 'otp' && v.length !== len)) return;
		sent = true;
		if (!(await store.sendOtp(v))) sent = false;
	}
</script>

<dialog bind:this={dialog} oncancel={(e) => { e.preventDefault(); store.cancelFetch(); }} aria-labelledby="login-title">
	{#if runBank}
		<header>
			<BankMark bank={runBank.txdb} size={20} />
			<h2 id="login-title">{runBank.label} {cardStep ? 'credit card' : 'login'}</h2>
		</header>
		{#if cardStep}
			<p class="lead">Next is the credit card. Use the browser on the Pennywise PC:</p>
			<ol class="steps">
				<li>Log in to {runBank.label}.</li>
				<li>Open your credit card, then <b>Unbilled Transactions</b>.</li>
				<li>Scroll slowly to the end. Pennywise reads along and saves by itself.</li>
			</ol>
		{:else if ask}
			<form onsubmit={(e) => { e.preventDefault(); send(); }}>
				{#if ask.kind === 'otp'}
					<label class="lead" for="bank-answer">Type the code {runBank.label} sent to your phone.</label>
					<!-- One real input over drawn cells: paste, the phone's SMS
					     suggestion and typing all work the same way. -->
					<div class="code" class:focused style:--n={len}>
						<div class="cells" aria-hidden="true">
							{#each { length: len } as _, i (i)}
								<span class:on={focused && !sent && i === Math.min(value.length, len - 1)}>{value[i] ?? ''}</span>
							{/each}
						</div>
						<input
							id="bank-answer"
							bind:this={box}
							{value}
							inputmode="numeric"
							autocomplete="one-time-code"
							readonly={sent}
							oninput={typed}
							onpaste={pasted}
							onfocus={() => (focused = true)}
							onblur={() => (focused = false)}
						/>
					</div>
					{#if ask.clipboard}<p class="hint">Or copy the code on the Pennywise PC: it fills in by itself.</p>{/if}
				{:else}
					<label class="lead" for="bank-answer">
						{ask.kind === 'captcha' ? `Type the letters and numbers ${runBank.label} shows.` : ask.kind === 'oauth' ? 'Sign in on the page below, then paste the full address it ends on.' : `${runBank.label} asks a question.`}
					</label>
					{#if ask.kind === 'captcha'}
						<div class="picture">
							{#if ask.picture}<img src={ask.picture} alt="CAPTCHA from {runBank.label}" />{:else}The picture did not come. Ask for a new one.{/if}
						</div>
					{:else if ask.url}
						<a class="link" href={ask.url} target="_blank" rel="noopener noreferrer">Open the sign-in page</a>
					{/if}
					<input
						id="bank-answer"
						class="answer"
						class:spaced={ask.kind === 'captcha'}
						bind:this={box}
						{value}
						autocomplete="off"
						autocapitalize="off"
						autocorrect="off"
						spellcheck="false"
						readonly={sent}
						oninput={typed}
					/>
					<div class="acts">
						{#if ask.kind === 'captcha'}
							<button type="button" class="btn quiet" disabled={sent} onclick={() => send('refresh')}>New picture</button>
						{/if}
						<button class="btn" disabled={sent || !value.trim()}>Send</button>
					</div>
				{/if}
			</form>
		{:else if qrStamp}
			<p class="lead">Scan this with the {runBank.label} app on your phone.</p>
			<div class="qr"><img src={status?.qr} alt="Login QR for {runBank.label}" /></div>
			<p class="hint">On the phone itself? Open pennywise on the PC to scan.</p>
		{/if}
		<p class="status" role="status">{ask && sent ? (ask.kind === 'otp' ? 'Checking the code…' : 'Checking…') : status?.message}</p>
		<footer><button class="btn" onclick={() => store.cancelFetch()}>{cardStep ? 'Skip card' : 'Cancel fetch'}</button></footer>
	{/if}
</dialog>

<style>
	dialog {
		border: 0;
		padding: 24px;
		border-radius: var(--r-xl);
		background: var(--raised);
		color: var(--fg);
		box-shadow: var(--elev);
		width: min(420px, calc(100vw - 32px));
	}
	dialog::backdrop {
		background: var(--scrim);
		backdrop-filter: blur(3px);
	}
	header {
		display: flex;
		align-items: center;
		gap: 10px;
	}
	h2 {
		margin: 0;
		font-size: 20px;
	}
	.lead {
		color: var(--dim-1);
		font-size: 15px;
	}
	.lead {
		display: block;
		margin: 16px 0;
	}
	.steps {
		margin: 0 0 16px;
		padding-left: 22px;
		display: grid;
		gap: 8px;
		font-size: 15px;
	}
	.code {
		position: relative;
		width: min(100%, calc(var(--n) * 54px - 8px));
		margin: 0 auto;
	}
	.cells {
		display: grid;
		grid-template-columns: repeat(var(--n), 1fr);
		gap: 8px;
	}
	.cells span {
		display: grid;
		place-items: center;
		height: 56px;
		font-family: var(--mono);
		font-size: 24px;
		font-weight: 700;
		border-radius: var(--r-lg);
		background: var(--surface);
		border: 2px solid transparent;
	}
	.cells .on {
		border-color: var(--accent);
	}
	/* The real input lies over the cells; only its text is hidden, so a long
	   press still offers Paste. */
	.code input {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		padding: 0;
		border: 0;
		outline: 0;
		background: transparent;
		color: transparent;
		caret-color: transparent;
		font-size: 16px;
	}
	.code input::selection {
		background: transparent;
		color: transparent;
	}
	.picture {
		display: grid;
		place-items: center;
		min-height: 96px;
		padding: 12px;
		border-radius: var(--r-lg);
		background: #fff;
		color: #333;
		font-size: 13px;
	}
	.picture img {
		width: min(280px, 100%);
		max-height: 120px;
		object-fit: contain;
	}
	.link {
		display: block;
		margin-bottom: 12px;
		color: var(--accent);
		font-weight: 700;
	}
	.answer {
		box-sizing: border-box;
		width: 100%;
		margin-top: 12px;
		padding: 12px 14px;
		font-size: 17px;
		color: var(--fg);
		border-radius: var(--r-lg);
		background: var(--surface);
		border: 2px solid transparent;
	}
	.answer:focus {
		outline: 0;
		border-color: var(--accent);
	}
	.spaced {
		font-family: var(--mono);
		font-size: 22px;
		letter-spacing: 0.2em;
		text-align: center;
	}
	.acts {
		display: flex;
		justify-content: flex-end;
		gap: 8px;
		margin-top: 12px;
	}
	.btn:disabled {
		opacity: 0.5;
	}
	.quiet {
		background: transparent;
	}
	.qr {
		display: grid;
		place-items: center;
		padding: 16px;
		border-radius: var(--r-xl);
		background: #0b1628;
	}
	.qr img {
		width: min(260px, 70vw);
		image-rendering: pixelated;
	}
	.hint,
	.status {
		font-size: 13px;
		color: var(--dim-2);
		text-align: center;
	}
	footer {
		display: flex;
		justify-content: flex-end;
	}
	.btn {
		font-weight: 700;
		padding: 10px 16px;
		border-radius: var(--r-lg);
		color: var(--accent-text);
		background: var(--accent-container);
	}
</style>
