<script lang="ts">
	// The bank asks something during a fetch: a code, the letters in a picture, its own question, a
	// sign-in page or a QR scan. This takes the focus until it is answered or the fetch is stopped.
	// An answer goes to the server and is kept nowhere: not in a log, a toast or the browser.
	import { onDestroy, untrack } from 'svelte';
	import { store } from '#lib/store.svelte.ts';
	import { time } from '#lib/format.ts';
	import { bankIn, codeFrom, copiedCode, type Ask } from './ask.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import Button from '#lib/ui/Button.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import CodeBoxes from '#lib/ui/CodeBoxes.svelte';
	import Segment from '#lib/ui/Segment.svelte';

	// One bank at a time. A second bank that asks must not empty a half-typed code, nor take it: its
	// name stands above, and a tap goes to it.
	let who = $state('');
	const asks = (f: { stage: string }) => f.stage === 'otp-needed' || f.stage === 'qr-ready';
	const status = $derived(store.fetchingNow.find((f) => f.bank === who) ?? null);
	const runBank = $derived(status ? store.banks.find((b) => b.id === who) : undefined);
	const asking = $derived(store.fetchingNow.filter((f) => f.bank === who || asks(f)));
	$effect.pre(() => {
		if (status && (asks(status) || waiting)) return;
		who = store.fetchingNow.find(asks)?.bank ?? '';
	});
	const ask = $derived<Ask | null>(status?.stage === 'otp-needed' ? (status.ask ?? null) : null);
	const qr = $derived(status?.stage === 'qr-ready');
	const last = $derived(who + (ask ? ':' + ask.n : ''));

	/** A code copied on this device while another bank could be meant. */
	let found = $state('');
	let sentFor = $state(''); // the question that has its answer; the dialog waits for the next step
	let answered = $state<Ask | null>(null);
	let text = $state('');
	let failed = $state('');
	let stopping = $state(false);
	let again = $state(0);
	let fails = $state(0); // a send that failed: new, empty boxes
	let ticker: ReturnType<typeof setInterval> | undefined;
	onDestroy(() => (clearInterval(ticker), clearTimeout(patience)));

	// After an answer the same question stays, locked, until the fetch says what comes next: a new
	// question, or a step that is not the check of this answer.
	let wasSaying = $state('');
	let tooLong = $state(false);
	let patience: ReturnType<typeof setTimeout> | undefined;
	const checking = $derived(status?.stage === 'running' && !tooLong && (status.message === wasSaying || /check/i.test(status.message ?? '')));
	const waiting = $derived(!!sentFor && (ask ? sentFor === `${who}:${ask.n}` : checking));
	const shown = $derived(ask ?? (waiting ? answered : null));
	const open = $derived(!!runBank && (!!shown || qr));
	const label = $derived(runBank?.label ?? 'The bank');
	// SBI and Axis send a new code when they are asked for one.
	const canResend = $derived(shown?.kind === 'otp' && /sbi|axis/i.test(label));
	const title = $derived(
		qr
			? `Scan with the ${label} app`
			: shown?.kind === 'captcha'
				? 'Type the letters in the picture'
				: shown?.kind === 'text'
					? `${label} asks a question`
					: shown?.kind === 'oauth'
						? `Sign in to ${label}`
						: `Type the code from ${label}`
	);
	const until = $derived(qr ? time(String(status?.expires ?? '')) : '');

	let dialog = $state<HTMLDialogElement>();
	let field = $state<HTMLInputElement>();
	$effect(() => {
		if (!dialog) return;
		if (open && !dialog.open) dialog.showModal();
		if (!open && dialog.open) dialog.close();
	});
	// A new question: empty the field and start again. Only the question's own number starts this:
	// the page asks the server every 1.5 s, and the same question must not empty a half-typed answer.
	$effect(() => {
		void last;
		untrack(() => {
			if (!ask || last === sentFor) return;
			sentFor = '';
			// Typed for this same question before another bank came in front.
			const was = typed.get(who);
			text = was && was.n === ask.n ? was.text : '';
			typed.delete(who);
			failed = '';
		});
	});
	// The next bank: what was asked or counted for the one before is not for this one.
	$effect.pre(() => {
		void who;
		untrack(() => {
			stopping = false;
			again = 0;
			found = '';
		});
	});
	$effect(() => {
		if (!open) {
			stopping = false;
			text = '';
			answered = null;
			sentFor = '';
		}
	});
	$effect(() => {
		if (field && !waiting) field.focus();
	});

	async function send(value: string) {
		if (!ask || waiting || !value.trim()) return;
		[sentFor, answered, failed, wasSaying, tooLong] = [last, ask, '', status?.message ?? '', false];
		clearTimeout(patience);
		patience = setTimeout(() => (tooLong = true), 20_000);
		text = found = '';
		if (/^\d+$/.test(value)) used.add(value);
		const to = who;
		const why = await store.answerBank(value, { job: status?.job ?? '', asks: ask.n });
		// Another bank is in front by now: this is not its error, and its half-typed code stays.
		if (why && who !== to) store.toast(`${store.bankLabel(to)}: ${why}`, 'debit');
		else if (why) [sentFor, failed, fails] = ['', why, fails + 1];
	}
	/** What was typed for each bank, while another one is in front. */
	const typed = new Map<string, { n: number | undefined; text: string }>();
	function turnTo(bank: string) {
		if (bank === who) return;
		typed.set(who, { n: ask?.n, text });
		who = bank;
		[text, sentFor, answered, failed] = ['', '', null, ''];

	}
	// The clipboard of this device. A browser gives it only on a tap; when the user let it once, also when
	// they come back from the SMS app. By itself only a code that was copied after the bank asked, and
	// only when no other bank can be meant.
	const canPaste = typeof navigator !== 'undefined' && !!navigator.clipboard?.readText;
	const used = new Set<string>();
	let before: string | null = null;
	const clip = () => navigator.clipboard.readText().catch(() => null);
	const allowed = async () => canPaste && (await navigator.permissions?.query({ name: 'clipboard-read' as PermissionName }).catch(() => null))?.state === 'granted';
	$effect(() => {
		void last;
		if (untrack(() => ask?.kind) !== 'otp') return;
		before = null;
		void (async () => { if (await allowed()) before = await clip(); })();
	});
	async function back() {
		const was = last;
		if (document.hidden || ask?.kind !== 'otp' || waiting || before === null || !(await allowed())) return;
		const t = await clip();
		const code = t === null || t === before ? '' : copiedCode(t, ask?.digits ?? 6);
		if (!code || used.has(code) || last !== was || waiting) return;
		const named = bankIn(t!), mine = store.banks.find((b) => b.id === who)?.txdb ?? '';
		// Only one fetch, or the SMS names this bank.
		if (named ? named !== mine : store.fetchingNow.length > 1) return void (named || (found = code));
		void send(code);
	}
	async function paste() {
		const t = await clip();
		if (t === null) return void (failed = 'The browser did not give the clipboard. Hold a box and choose Paste.');
		const code = copiedCode(t, ask?.digits ?? 6) || (/\d/.test(t) ? codeFrom(t, ask?.digits ?? 6) : '');
		if (code.length !== (ask?.digits ?? 6)) return void (failed = `There is no code of ${ask?.digits ?? 6} digits in the clipboard.`);
		void send(code);
	}
	function resend() {
		void send('resend');
		again = 30;
		clearInterval(ticker);
		ticker = setInterval(() => --again <= 0 && clearInterval(ticker), 1000);
	}
</script>

<svelte:document onvisibilitychange={back} />
<svelte:window onfocus={back} />

<dialog bind:this={dialog} oncancel={(e) => { e.preventDefault(); stopping = !stopping; }} aria-labelledby="login-title">
	{#if open && runBank}
		<header>
			<BankMark bank={runBank.txdb} size={20} />
			<h2 id="login-title">{title}</h2>
			<button type="button" class="x" aria-label="Stop {label}" onclick={() => (stopping = true)}><svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6 6l12 12M18 6L6 18" /></svg></button>
		</header>
		{#if asking.length > 1}
			<div class="who"><Segment full label="Bank that asks" value={who} onpick={turnTo} options={asking.map((f) => ({ id: f.bank, label: store.bankLabel(f.bank) }))} /></div>
		{/if}
		{#if stopping}
			<p class="lead">Stop {label}? Nothing of it is saved until it is done. The other banks go on.</p>
			<footer>
				<Button kind="quiet" onclick={() => (stopping = false)}>Go on</Button>
				<Button kind="danger" onclick={() => store.cancelFetch(who)}>Stop {label}</Button>
			</footer>
		{:else if qr}
			<div class="qr"><img src={status?.qr} alt="Login code for {label}" /></div>
			<p class="lead mid">{until ? `Valid until ${until}. ` : ''}On this phone? It cannot scan its own screen: open pennywise on the PC.</p>
		{:else if shown}
			<form onsubmit={(e) => { e.preventDefault(); void send(text); }}>
				{#if shown.kind === 'otp'}
					<p class="lead">It comes as an SMS on your phone.{shown.clipboard ? ' A code that you copy on the PC goes in by itself.' : ''}</p>
					{#if shown.copied || found}
						<Button kind="main" disabled={waiting} onclick={() => send(found || 'copied')}>Use the copied code ••{found ? found.slice(-2) : shown.copied} for {label}</Button>
					{/if}
					{#key `${last}/${fails}`}<CodeBoxes length={shown.digits} label="Code from {label}" disabled={waiting} bad={shown.wrong && !waiting} onfull={send} value={text} onchange={(t) => (text = t)} />{/key}
					{#if canPaste}<Button kind="quiet" disabled={waiting} onclick={paste}><Icon name="copy" size={16} /> Paste the code</Button>{/if}
				{:else}
					{#if shown.kind === 'captcha'}
						{#if shown.picture}<div class="pic"><img src={shown.picture} alt="Letters to type" /></div>{:else}<p class="lead">The picture did not come. Stop the fetch and try again.</p>{/if}
					{:else if shown.kind === 'oauth'}
						<p class="lead">Sign in on the page of {label}. Then copy the whole address of the last page and paste it here.</p>
						{#if shown.url}<a class="out" href={shown.url} target="_blank" rel="noreferrer noopener">Open the sign-in page</a>{/if}
					{/if}
					<label>
						<span>{shown.kind === 'captcha' ? 'Letters and numbers' : shown.kind === 'oauth' ? 'Address of the last page' : shown.prompt || `Your answer for ${label}`}</span>
						<input bind:this={field} bind:value={text} disabled={waiting} autocomplete="off" autocapitalize="none" autocorrect="off" spellcheck="false" />
					</label>
					<Button kind="main" type="submit" busy={waiting} disabled={!text.trim() && !waiting}>{waiting ? 'Checking…' : 'Send'}</Button>
				{/if}
				<p class="state" class:bad={!waiting && !!(failed || shown.wrong)} role="status">
					{waiting ? 'Checking the answer…' : failed || shown.why}
				</p>
			</form>
			<footer>
				{#if canResend}<Button kind="quiet" disabled={again > 0 || waiting} onclick={resend}>{again > 0 ? `New code in ${again} s` : 'Send a new code'}</Button>{/if}
				<Button kind="quiet" onclick={() => (stopping = true)}>Stop the fetch</Button>
			</footer>
		{/if}
	{/if}
</dialog>

<style>
	dialog {
		border: 0;
		padding: 16px 20px 12px;
		border-radius: var(--r-xl);
		background: var(--raised);
		color: var(--fg);
		box-shadow: var(--elev);
		width: min(420px, calc(100vw - 24px));
		max-height: calc(100dvh - 24px);
	}
	/* Under the finger, over the keyboard. */
	@media (max-width: 479px) { dialog { margin-top: 12px; padding: 12px 16px 8px; } }
	dialog::backdrop { background: var(--scrim); }
	header { display: flex; align-items: center; gap: 10px; min-height: 44px; }
	h2 { flex: 1; min-width: 0; margin: 0; font-size: 18px; line-height: 1.25; }
	.x { flex: none; width: 44px; height: 44px; margin-right: -10px; display: grid; place-items: center; border-radius: var(--r-md); color: var(--dim-2); }
	.x svg { width: 18px; height: 18px; fill: none; stroke: currentColor; stroke-width: 2; stroke-linecap: round; }
	form { display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; margin: 6px 0 0; }
	p { margin: 0; }
	.lead { color: var(--dim-1); font-size: 14px; line-height: 1.45; }
	.lead.mid { text-align: center; margin: 12px 0 8px; }
	.pic { display: grid; place-items: center; padding: 10px; border-radius: var(--r-md); background: #fff; }
	.pic img { min-height: 72px; max-width: 100%; object-fit: contain; }
	label { display: grid; gap: 6px; font-size: 14px; font-weight: 600; overflow-wrap: anywhere; }
	label input { width: 100%; height: 46px; padding: 0 12px; border-radius: var(--r-md); border: 1px solid var(--border-normal); background: var(--surface); color: var(--fg); font: 500 16px var(--sans); }
	label input:focus { outline: 2px solid var(--focus); border-color: transparent; }
	.out { color: var(--accent-text); font-size: 14px; font-weight: 700; min-height: 32px; }
	.state { min-height: 20px; font-size: 13px; color: var(--dim-2); }
	.state.bad { color: var(--debit); }
	.who { margin: 4px 0 8px; }
	.qr { display: grid; place-items: center; padding: 16px; border-radius: var(--r-lg); background: #fff; margin-top: 8px; }
	.qr img { width: min(260px, 70vw); image-rendering: pixelated; }
	footer { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 8px; margin: 4px -8px 0; }
</style>
