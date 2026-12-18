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
		{#if needsOtp}
			<p class="lead">Type the code {runBank.label} sent to your phone.</p>
			<div class="boxes" role="group" aria-label="One-time code">
				{#each digits as d, i (i)}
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
		<p class="status">{status?.message}</p>
		<footer><button class="btn" onclick={() => store.cancelFetch()}>Cancel fetch</button></footer>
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
	.boxes {
		display: flex;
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
