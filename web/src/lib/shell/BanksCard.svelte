<script lang="ts">
	// Settings → Banks for Pennywise 2: add a bank, save or change its login
	// (kept encrypted in your vault), test a fetch, remove it. Talks to
	// /api/v1/banks directly (crates/server/src/api.rs bank_*).
	import { onMount } from 'svelte';
	import { p2 } from '#lib/p2/client.ts';
	import { invalidate } from '#lib/p2/bridge.ts';
	import { store } from '#lib/store.svelte.ts';
	import BankMark from '#lib/ui/BankMark.svelte';

	let { i = 1 }: { i?: number } = $props();

	const NAMES: Record<string, string> = { sbi: 'SBI', hdfc: 'HDFC', icici: 'ICICI', axis: 'Axis', indmoney: 'INDmoney' };
	const QR = ['hdfc', 'icici'];
	// QR banks that may also keep a login (the fetch then uses it with an SMS OTP).
	const OPTIONAL = ['hdfc', 'icici'];
	const needsLogin = (b: string) => !QR.includes(b) && b !== 'indmoney';
	// SBI's ten security questions (crates/server/src/api.rs SBI_QUESTIONS).
	const QUESTIONS: [string, string][] = [
		['pet', "Your pet's name"],
		['car', 'Your first car'],
		['teacher', 'Your favourite teacher'],
		['friend', 'Your best friend'],
		['hospital', 'The hospital you were born in'],
		['book', 'Your favourite book'],
		['school', 'Your first school'],
		['vacation', 'Your favourite holiday place'],
		['restaurant', 'Your favourite restaurant'],
		['maiden', "Your mother's maiden name"]
	];

	let banks = $state<any[]>([]);
	// This server may take an OTP from its own PC's clipboard (admin only).
	let canPaste = $state(false);
	let paste = $state(true);
	let open = $state<string | null>(null);
	let adding = $state(false);
	let newBank = $state('sbi');
	let label = $state('');
	let user = $state('');
	let pass = $state('');
	let answers = $state<Record<string, string>>({});
	let busy = $state(false);
	// The log of the last fetches of one bank (steps, and per account what was read, saved, matched or held).
	let logOpen = $state<string | null>(null);
	let logs = $state<any[]>([]);
	let logSeq = $state<number | null>(null);
	async function toggleLog(b: any) {
		if (logOpen === b.id) {
			logOpen = null;
			return;
		}
		try {
			logs = (await p2(`/banks/${b.id}/log`)).logs ?? [];
			logSeq = logs[0]?.seq ?? null;
			logOpen = b.id;
		} catch (e) {
			fail(e);
		}
	}
	const when = (t: string) => new Date(t).toLocaleString();
	const logText = (l: any) =>
		[
			`${l.full ? 'Fetch all' : 'New only'} · ${l.outcome} · ${when(l.started_at)}`,
			l.error ? `Error: ${l.error}` : '',
			...(l.result?.accounts ?? []).map(
				(a: any) => `${a.name}: ${a.read} read · ${a.new} new · ${a.already_saved} already saved · ${a.held} held${a.from ? ` · ${a.from} to ${a.to}` : ''}${a.skipped ? ' · skipped (page blank)' : ''}`
			),
			...(l.warnings ?? []).map((w: string) => `Warning: ${w}`),
			'',
			...(l.steps ?? [])
		]
			.filter((x, i) => x !== '' || i > 0)
			.join('\n');
	async function copyLog(l: any) {
		try {
			await navigator.clipboard.writeText(logText(l));
			store.toast('Log copied.', 'credit');
		} catch (e) {
			fail(e);
		}
	}
	const fail = (e: unknown) => store.toast((e as Error).message, 'debit');

	let notLoaded = $state('');
	async function load() {
		try {
			const v = await p2('/views/banks');
			banks = v.banks ?? [];
			canPaste = !!v.clipboard;
			notLoaded = '';
		} catch (e) {
			notLoaded = (e as Error).message || 'no answer from the server';
		}
	}
	onMount(load);
	function reset() {
		label = user = pass = '';
		answers = {};
		paste = true;
	}
	async function setOption(b: any, key: 'otp_clipboard' | 'card_fetch', box: HTMLInputElement) {
		const on = box.checked;
		try {
			await p2(`/banks/${b.id}/options`, { body: { [key]: on } });
			b[key] = on;
			if (key === 'card_fetch') await store.loadBanks();
		} catch (e) {
			box.checked = !on;
			fail(e);
		}
	}
	async function changed() {
		invalidate();
		await load();
		await store.loadBanks();
	}

	async function add() {
		busy = true;
		try {
			const body: any = { bank: newBank };
			if (label.trim()) body.label = label.trim();
			if (needsLogin(newBank)) {
				body.username = user;
				body.password = pass;
				if (newBank === 'sbi') body.answers = { ...answers };
				if (canPaste) body.otp_clipboard = paste;
			}
			await p2('/banks', { body });
			reset();
			adding = false;
			await changed();
			store.toast(`${NAMES[newBank]} added.`, 'credit');
		} catch (e) {
			fail(e);
		} finally {
			busy = false;
		}
	}
	async function saveLogin(b: any) {
		busy = true;
		try {
			const body: any = { username: user, password: pass };
			if (b.bank === 'sbi' && Object.keys(answers).length) body.answers = { ...answers };
			await p2(`/banks/${b.id}/login`, { body });
			reset();
			await changed();
			store.toast('Login saved.', 'credit');
		} catch (e) {
			fail(e);
		} finally {
			busy = false;
		}
	}
	let removing = $state<string | null>(null);
	async function remove(b: any) {
		try {
			await p2(`/banks/${b.id}/remove`, { body: {} });
			removing = null;
			open = null;
			await changed();
			store.toast(`${b.label || NAMES[b.bank]} removed. Its accounts and payments stay.`, 'credit');
		} catch (e) {
			fail(e);
		}
	}
	const stateText = (b: any) =>
		!needsLogin(b.bank) ? (b.bank === 'indmoney' ? 'ready · signs in on its page' : OPTIONAL.includes(b.bank) && b.login_saved ? (b.bank === 'icici' ? 'ready · saved login' : 'ready · OTP login') : 'ready · QR login') : b.has_login ? 'ready · OTP login' : 'login needed';
</script>

<section class="card stagger-in" style="--i: {i}">
	<h2>Banks</h2>
	<p class="cap dim1">pennywise fetches from your bank's own website, on this PC, only when you press Fetch. A login is kept encrypted in your vault and is never sent back to this page.</p>
	<ul class="banks">
		{#each banks as b (b.id)}
			<li>
				<button class="bank-head" aria-expanded={open === b.id} onclick={() => ((open = open === b.id ? null : b.id), reset())}>
					<BankMark bank={NAMES[b.bank] ?? b.bank} size={16} />
					<span class="b">{b.label || NAMES[b.bank]}</span>
					<span class="cap state" class:credit={!needsLogin(b.bank) || b.has_login} class:dim2={needsLogin(b.bank) && !b.has_login}>{stateText(b)}</span>
				</button>
				{#if open === b.id}
					<div class="bank-body">
						{#if needsLogin(b.bank)}
							<form class="stack" onsubmit={(e) => (e.preventDefault(), saveLogin(b))}>
								<span class="label">{b.has_login ? 'Change the login' : 'Login'}</span>
								<input bind:value={user} placeholder="User id" autocomplete="off" spellcheck="false" />
								<input type="password" bind:value={pass} placeholder="Password" autocomplete="new-password" />
								{#if b.bank === 'sbi'}
									{@render sbiAnswers(b.answers_saved ?? [])}
								{/if}
								<button class="btn primary" disabled={busy || !user || !pass}>Save login</button>
							</form>
							{#if canPaste}
								{@render pasteBox(b.otp_clipboard !== false, (el) => setOption(b, 'otp_clipboard', el))}
							{/if}
							{#if typeof b.card_fetch === 'boolean'}
								<label class="check">
									<input type="checkbox" checked={b.card_fetch} onchange={(e) => setOption(b, 'card_fetch', e.currentTarget)} />
									<span>
										Read the credit card too
										<small class="dim2">After the savings account, {NAMES[b.bank]} opens in this PC's browser. You log in and scroll the payments; pennywise reads them.</small>
									</span>
								</label>
							{/if}
						{:else}
							{#if OPTIONAL.includes(b.bank)}
								<p class="cap dim1">{b.login_saved ? (b.bank === 'icici' ? 'ICICI logs in with the saved login. If it asks for an OTP or a CAPTCHA, you scan a QR code instead.' : `${NAMES[b.bank]} logs in with the saved login and an SMS OTP.`) : `${NAMES[b.bank]} logs in with a QR scan in its app. Save a login to use a password ${b.bank === 'icici' ? 'instead' : 'and an SMS OTP instead'}.`}</p>
								<form class="stack" onsubmit={(e) => (e.preventDefault(), saveLogin(b))}>
									<span class="label">{b.login_saved ? 'Change the login' : 'Login (optional)'}</span>
									<input bind:value={user} placeholder={b.bank === 'icici' ? 'User ID' : 'Customer ID'} autocomplete="off" spellcheck="false" />
									<input type="password" bind:value={pass} placeholder="Password" autocomplete="new-password" />
									<button class="btn primary" disabled={busy || !user || !pass}>Save login</button>
								</form>
							{:else}
								<p class="cap dim1">{NAMES[b.bank]} logs in with a QR scan in its app when you fetch. Nothing to type here.</p>
							{/if}
						{/if}
						<span class="buttons">
							<button class="btn" disabled={!!store.running || (needsLogin(b.bank) && !b.has_login)} onclick={() => store.startFetch(b.id)}>Test fetch</button>
							<button class="btn" title="Reads every statement the bank keeps. Slow: run it once." disabled={!!store.running || (needsLogin(b.bank) && !b.has_login)} onclick={() => store.startFetch(b.id, true)}>Fetch all history</button>
							<button class="btn" onclick={() => toggleLog(b)}>{logOpen === b.id ? 'Hide log' : 'Fetch log'}</button>
							<button class="btn quiet" onclick={() => (removing = removing === b.id ? null : b.id)}>Remove</button>
						</span>
						{#if logOpen === b.id}
							<div class="logs">
								{#if logs.length === 0}<p class="cap dim2">No fetch is kept yet. Press Fetch; its log shows here.</p>{/if}
								{#each logs as l (l.seq)}
									<details open={l.seq === logSeq}>
										<summary>
											<b>{l.full ? 'Fetch all' : 'New only'}</b> · {l.outcome} · {when(l.started_at)}
											{#if l.result}· {l.result.lines} read · {l.result.added} new · {l.result.matched} already saved{#if l.result.held} · <span class="debit">{l.result.held} need review</span>{/if}{/if}
										</summary>
										{#if l.error}<p class="cap debit">{l.error}</p>{/if}
										{#each l.result?.accounts ?? [] as a (a.name)}
											<p class="cap">{a.name}: {a.read} read · {a.new} new · {a.already_saved} already saved · {a.held} held{a.from ? ` · ${a.from} to ${a.to}` : ''}{a.skipped ? ' · skipped (page blank)' : ''}</p>
										{/each}
										{#each l.warnings ?? [] as w, wi (wi)}<p class="cap debit">{w}</p>{/each}
										<pre class="steps">{(l.steps ?? []).join('\n')}</pre>
										<button class="btn quiet" onclick={() => copyLog(l)}>Copy log</button>
									</details>
								{/each}
							</div>
						{/if}
						{#if removing === b.id}
							<p class="cap">Remove {b.label || NAMES[b.bank]} and forget its login? Its accounts and payments stay.</p>
							<button class="btn danger" onclick={() => remove(b)}>Remove the bank</button>
						{/if}
					</div>
				{/if}
			</li>
		{/each}
	</ul>
	{#if notLoaded}<p class="cap debit" role="alert">Your banks did not load ({notLoaded}). <button class="btn small" onclick={load}>Try again</button></p>{:else if banks.length === 0 && !adding}<p class="cap dim2">No bank yet.</p>{/if}

	{#if adding}
		<form class="stack" onsubmit={(e) => (e.preventDefault(), add())}>
			<span class="label">Add a bank</span>
			<select bind:value={newBank}>
				{#each Object.entries(NAMES) as [k, n] (k)}<option value={k}>{n}</option>{/each}
			</select>
			<input bind:value={label} placeholder="Name it (optional), e.g. SBI salary" />
			{#if needsLogin(newBank)}
				<input bind:value={user} placeholder="User id" autocomplete="off" spellcheck="false" />
				<input type="password" bind:value={pass} placeholder="Password" autocomplete="new-password" />
				{#if newBank === 'sbi'}{@render sbiAnswers([])}{/if}
				{#if canPaste}{@render pasteBox(paste, (el) => (paste = el.checked))}{/if}
			{:else}
				<p class="cap dim1">{NAMES[newBank]} needs no saved login: {newBank === 'indmoney' ? 'you sign in on its page' : 'you scan a QR code in its app'} when you fetch.</p>
			{/if}
			<span class="buttons">
				<button class="btn primary" disabled={busy || (needsLogin(newBank) && (!user || !pass))}>Add bank</button>
				<button class="btn quiet" type="button" onclick={() => ((adding = false), reset())}>Cancel</button>
			</span>
		</form>
	{:else}
		<button class="btn" onclick={() => ((adding = true), reset())}>Add a bank</button>
	{/if}
</section>

{#snippet pasteBox(on: boolean, set: (el: HTMLInputElement) => void)}
	<label class="check">
		<input type="checkbox" checked={on} onchange={(e) => set(e.currentTarget)} />
		<span>
			Paste the OTP from this PC's clipboard
			<small class="dim2">When the bank asks for a code and one of the right length is copied here, it is sent by itself.</small>
		</span>
	</label>
{/snippet}

{#snippet sbiAnswers(saved: string[])}
	<details>
		<summary class="cap">SBI security answers (optional){saved.length ? ` · ${saved.length} saved` : ''}</summary>
		<p class="cap dim3">SBI sometimes asks one of the 3 questions you picked. Fill in yours so the fetch can answer. Leave the others empty.</p>
		{#each QUESTIONS as [k, q] (k)}
			<label class="ans">
				<span class="cap">{q}{saved.includes(k) ? ' · saved' : ''}</span>
				<input type="password" autocomplete="off" value={answers[k] ?? ''} oninput={(e) => (answers[k] = (e.currentTarget as HTMLInputElement).value)} />
			</label>
		{/each}
	</details>
{/snippet}

<style>
	.banks {
		list-style: none;
		padding: 0;
		margin: 8px 0;
		display: grid;
		gap: 6px;
	}
	.bank-head {
		display: flex;
		align-items: center;
		gap: 8px;
		width: 100%;
		min-height: 44px;
		background: none;
		border: 0;
		text-align: left;
	}
	.b {
		font-weight: 700;
	}
	.state {
		margin-left: auto;
	}
	.logs {
		display: grid;
		gap: 6px;
	}
	.steps {
		max-height: 220px;
		overflow: auto;
		margin: 6px 0;
		font-size: 12px;
		white-space: pre-wrap;
	}
	.bank-body {
		padding: 0 0 12px 24px;
		display: grid;
		gap: 8px;
	}
	.stack {
		display: grid;
		gap: 8px;
		margin: 8px 0;
	}
	.stack input,
	.stack select,
	.ans input {
		min-height: 44px;
		width: 100%;
	}
	.label {
		font-weight: 700;
	}
	.buttons {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}
	.ans {
		display: grid;
		gap: 4px;
		margin-top: 6px;
	}
	.check {
		display: flex;
		align-items: flex-start;
		gap: 10px;
		min-height: 44px;
		padding: 4px 0;
	}
	.stack .check input,
	.check input {
		flex: none;
		width: 20px;
		height: 20px;
		min-height: 0;
		padding: 0;
		margin: 1px 0 0;
		accent-color: var(--accent);
	}
	.check small {
		display: block;
		font-size: 13px;
	}
	.danger {
		color: var(--debit, #c33);
	}
</style>
