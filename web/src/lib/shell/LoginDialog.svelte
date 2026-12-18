<script lang="ts">
	// The bank asks for a QR scan or a one-time code during a fetch. This
	// takes focus until the step is done or cancelled.
	import { store } from '#lib/store.svelte.ts';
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

	let digits = $state<string[]>(['', '', '', '', '', '']);
	let boxes: HTMLInputElement[] = [];
	function setDigit(i: number, v: string) {
		const clean = v.replace(/\D/g, '');
		if (clean.length > 1) return fill(clean);
		digits[i] = clean;
		if (clean && i < 5) boxes[i + 1]?.focus();
		if (digits.every((d) => d)) submit();
	}
	function fill(code: string) {
		const c = code.replace(/\D/g, '').slice(0, 6).split('');
		digits = [...c, ...Array(6 - c.length).fill('')];
		boxes[Math.min(c.length, 5)]?.focus();
		if (c.length === 6) submit();
	}
	function key(i: number, e: KeyboardEvent) {
		if (e.key === 'Backspace' && !digits[i] && i > 0) boxes[i - 1]?.focus();
		if (e.key === 'Enter') submit();
	}
	function submit() {
		const code = digits.join('');
		if (code.length < 4) return;
		store.sendOtp(code);
		digits = ['', '', '', '', '', ''];
	}
</script>

<dialog bind:this={dialog} oncancel={(e) => { e.preventDefault(); store.cancelFetch(); }} aria-labelledby="login-title">
	{#if runBank}
		<header>
			<BankMark bank={runBank.txdb} size={20} />
			<h2 id="login-title">{runBank.label} {cardStep ? 'credit card' : 'login'}</h2>
		</header>
<<<<<<< HEAD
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
=======
		{#if needsOtp}
			<p class="lead">Type the code {runBank.label} sent to your phone.</p>
			<div class="boxes" role="group" aria-label="One-time code">
				{#each digits as d, i (i)}
>>>>>>> parent of 9942148 (Bank login: the owner types the CAPTCHA, one OTP box that takes any paste, SBI form checked before it is sent; Axis lists its cards; axis-all and axis-update scripts)
					<input
						bind:this={boxes[i]}
						value={d}
						inputmode="numeric"
						autocomplete={i === 0 ? 'one-time-code' : 'off'}
						maxlength={i === 0 ? 6 : 1}
						aria-label="Digit {i + 1}"
						oninput={(e) => setDigit(i, (e.currentTarget as HTMLInputElement).value)}
						onkeydown={(e) => key(i, e)}
						onpaste={(e) => {
							e.preventDefault();
							fill(e.clipboardData?.getData('text') ?? '');
						}}
					/>
				{/each}
			</div>
		{:else if qrStamp}
			<p class="lead">Scan this with the {runBank.label} app on your phone.</p>
			<div class="qr"><img src={status?.qr} alt="Login QR for {runBank.label}" /></div>
			<p class="hint">On the phone itself? Open pennywise on the PC to scan.</p>
		{/if}
<<<<<<< HEAD
		<p class="status" role="status">{ask && sent ? (ask.kind === 'otp' ? 'Checking the code…' : 'Checking…') : status?.message}</p>
		<footer><button class="btn" onclick={() => store.cancelFetch()}>{cardStep ? 'Skip card' : 'Cancel fetch'}</button></footer>
=======
		<p class="status">{status?.message}</p>
		<footer><button class="btn" onclick={() => store.cancelFetch()}>Cancel fetch</button></footer>
>>>>>>> parent of 9942148 (Bank login: the owner types the CAPTCHA, one OTP box that takes any paste, SBI form checked before it is sent; Axis lists its cards; axis-all and axis-update scripts)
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
<<<<<<< HEAD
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
=======
	.boxes {
		display: flex;
>>>>>>> parent of 9942148 (Bank login: the owner types the CAPTCHA, one OTP box that takes any paste, SBI form checked before it is sent; Axis lists its cards; axis-all and axis-update scripts)
		gap: 8px;
		justify-content: center;
	}
	.boxes input {
		width: 46px;
		height: 56px;
		text-align: center;
		font-family: var(--mono);
		font-size: 24px;
		font-weight: 700;
		border-radius: var(--r-lg);
		background: var(--surface);
		border: 2px solid transparent;
	}
	.boxes input:focus {
		border-color: var(--accent);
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
