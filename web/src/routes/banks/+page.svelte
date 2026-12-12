<script lang="ts">
	import BankMark from '#lib/BankMark.svelte';
	import { onMount } from 'svelte';
	import { api, message } from '#lib/api.ts';
	import Sheet from '#lib/Sheet.svelte';
	import Fresh from '#lib/Fresh.svelte';
	import { buzz } from '#lib/haptics.ts';
	import { goto } from '$app/navigation';
	import { page } from '$app/state';
	import { fetchJob, finished, onFetchEnd, showFetch, startFetch } from '#lib/fetchjob.svelte.ts';

	type Bank = {
		id: string;
		bank: string;
		label: string;
		has_login: boolean;
		accounts: { account_id: string; name: string }[];
		last_run: { at: string; added: number; matched: number; held: number } | null;
		held: number;
		answers_saved?: string[];
	};
	type Kind = 'sbi' | 'hdfc' | 'icici' | 'axis' | 'indmoney';
	type BankInfo = { id: Kind; name: string; login: 'password' | 'qr' | 'signin'; how: string };

	// How each bank logs in. The server keeps the same rule (bank::needs_login).
	const BANKS: BankInfo[] = [
		{ id: 'sbi', name: 'SBI', login: 'password', how: 'User id and password, then an OTP' },
		{ id: 'hdfc', name: 'HDFC', login: 'qr', how: 'Scan a QR code with the HDFC app' },
		{ id: 'icici', name: 'ICICI', login: 'qr', how: 'Scan a QR code with the ICICI app' },
		{ id: 'axis', name: 'Axis', login: 'password', how: 'Customer id and password, then an OTP' },
		{ id: 'indmoney', name: 'INDmoney', login: 'signin', how: "Sign in once on INDmoney's own page" }
	];
	const info = (bank: string) => BANKS.find((b) => b.id === bank) ?? BANKS[0];

	let banks = $state<Bank[]>([]);
	let loaded = $state(false);
	let error = $state('');
	let adding = $state(false);
	let picked = $state<BankInfo | null>(null);
	let login = $state<Bank | null>(null);
	let username = $state('');
	let password = $state('');
	// SBI's ten security questions (ids match the fetcher's secq.py).
	const SBI_QUESTIONS: [string, string][] = [
		['pet', 'What was the name of your first pet?'],
		['car', 'What was the make and model of your first car?'],
		['teacher', 'What is the name of your favourite teacher?'],
		['friend', 'What is the name of your favourite childhood friend?'],
		['hospital', 'What is the name of the hospital where you were born?'],
		['book', 'What is your favourite book or author?'],
		['school', 'What is the name of your first school?'],
		['vacation', 'What is the name of your favourite vacation destination?'],
		['restaurant', 'What is the name of your favourite restaurant?'],
		['maiden', "What is your mother's maiden name?"]
	];
	let answers = $state<Record<string, string>>({});
	let forget = $state<Record<string, boolean>>({});
	function answerBody() {
		const out: Record<string, string> = {};
		for (const [k] of SBI_QUESTIONS) {
			if (forget[k]) out[k] = '';
			else if (answers[k]?.trim()) out[k] = answers[k].trim();
		}
		return Object.keys(out).length ? { answers: out } : {};
	}
	let busy = $state(false);


	async function load() {
		try {
			const r = await api<{ banks: Bank[] }>('/views/banks');
			banks = r.banks;
			if (page.url.searchParams.get('fetch') === '1') {
				goto('/banks', { replaceState: true });
				const ready = banks.filter((b) => b.has_login);
				if (!finished(fetchJob.job)) showFetch();
				else if (ready.length === 1) fetchBank(ready[0]);
				else if (!banks.length) openAdd();
			}
		} catch (e) {
			error = message(e);
		}
		loaded = true;
	}

	onMount(() => {
		load();
		return onFetchEnd(load);
	});

	function openAdd() {
		answers = {};
		forget = {};
		username = '';
		password = '';
		error = '';
		picked = null;
		adding = true;
	}

	function openLogin(b: Bank) {
		answers = {};
		forget = {};
		username = '';
		password = '';
		error = '';
		confirming = false;
		login = b;
	}

	function closeForm() {
		adding = false;
		login = null;
		picked = null;
		confirming = false;
	}

	async function save(e: Event) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			if (login) await api(`/banks/${login.id}/login`, { body: { username, password, ...(login.bank === 'sbi' ? answerBody() : {}) } });
			else if (picked?.login === 'password')
				await api('/banks', { body: { bank: picked.id, username, password, ...(picked.id === 'sbi' ? answerBody() : {}) } });
			else if (picked) await api('/banks', { body: { bank: picked.id } });
			password = '';
			closeForm();
			buzz('select');
			await load();
		} catch (err) {
			error = message(err);
			buzz('warn');
		}
		busy = false;
	}

	async function fetchBank(b: Bank, full = false) {
		error = '';
		try {
			await startFetch(b.id, full);
		} catch (e) {
			error = message(e);
			buzz('warn');
		}
	}

	let confirming = $state(false);
	async function remove(b: Bank) {
		if (!confirming) {
			confirming = true;
			return;
		}
		try {
			await api(`/banks/${b.id}/remove`, { body: {} });
			closeForm();
			await load();
		} catch (e) {
			error = message(e);
		}
	}

	const when = (s: string) => new Date(s).toLocaleString('en-IN', { dateStyle: 'medium', timeStyle: 'short' });
	const running = $derived(!finished(fetchJob.job));
	const formBank = $derived(login ? info(login.bank) : picked);
</script>

<div class="spread title">
	<h1>Banks</h1>
	{#if banks.length}<button onclick={openAdd}>Add bank</button>{/if}
</div>
<p class="muted lead">
	Pennywise reads your payments from your bank. The first fetch reads all the history the bank shows. Later
	fetches read only what is new.
</p>

{#if error && !adding && !login}<div class="error" role="alert">{error}</div>{/if}

{#if running && fetchJob.view !== 'full'}
	<button class="notice" onclick={showFetch}>A fetch is running. Tap to see it.</button>
{/if}

{#if loaded && !banks.length}
	<div class="empty">
		<p class="empty-title">No bank yet</p>
		<p class="muted">Add your bank to start. A login you save is kept encrypted in your vault.</p>
		<button class="primary" onclick={openAdd}>Add bank</button>
	</div>
{/if}

<ul class="banks">
	{#each banks as b (b.id)}
		<li>
			<div class="bank">
				<span class="ring" aria-hidden="true"><BankMark bank={b.bank as Kind} size={26} /></span>
				<div class="info">
					<strong>{b.label}</strong>
					<span class="muted small">
						{#if b.last_run}Last fetch {when(b.last_run.at)} · {b.last_run.added} new{:else}Not fetched yet{/if}
					</span>
				</div>
				<button class="primary" disabled={running || !b.has_login} onclick={() => (buzz('tap'), fetchBank(b))}>Fetch</button>
			</div>
			{#if b.accounts.length}
				<ul class="accts muted small">
					{#each b.accounts as a (a.account_id)}<li><Fresh account={a.account_id} label /> · {a.name}</li>{/each}
				</ul>
			{/if}
			<div class="row foot">
				{#if b.held}<a class="tag warn" href="/held">{b.held} {b.held === 1 ? 'line needs' : 'lines need'} a look</a>{/if}
				{#if !b.has_login}<span class="tag warn">Save the login to fetch</span>{/if}
				<button class="link" onclick={() => openLogin(b)}>
					{info(b.bank).login === 'password' ? 'Change login' : 'Settings'}
				</button>
				{#if b.has_login}
					<button
						class="link"
						disabled={!!fetchJob.job && !finished(fetchJob.job)}
						title="Reads everything the bank still shows. Saved payments are matched, not added twice."
						onclick={() => fetchBank(b, true)}>Read all history again</button>
				{/if}
			</div>
		</li>
	{/each}
</ul>

{#if adding || login}
	<Sheet
		title={login ? login.label : picked ? `Add ${picked.name}` : 'Add bank'}
		onclose={closeForm}
	>
		{#if adding && !picked}
			<ul class="picker" aria-label="Banks">
				{#each BANKS.filter((k) => k.id !== 'indmoney') as k (k.id)}
					<li>
						<button class="pick" onclick={() => (buzz('tap'), (picked = k))}>
							<span class="ring" aria-hidden="true"><BankMark bank={k.id} size={26} /></span>
							<span class="info">
								<strong>{k.name}</strong>
								<span class="muted small">{k.how}</span>
							</span>
						</button>
					</li>
				{/each}
			</ul>
		{:else if formBank}
			<form class="stack" onsubmit={save}>
				{#if formBank.login === 'password'}
					<label>
						{formBank.id === 'axis' ? 'Axis customer id' : `${formBank.name} user id`}
						<input bind:value={username} autocomplete="off" maxlength="100" required />
					</label>
					<label>Password<input type="password" bind:value={password} autocomplete="off" maxlength="100" required /></label>
					<p class="muted small">Saved encrypted in your vault. You type only the OTP when you fetch.</p>
					{#if formBank.id === 'sbi'}
						{@const saved = login?.answers_saved ?? []}
						<details class="secq">
							<summary>Security questions (optional){#if saved.length} · {saved.length} saved{/if}</summary>
							<p class="muted small">
								SBI sometimes asks one of these after the login. Fill in the ones you set up with SBI, and the
								fetch answers by itself. A question with no answer here is asked in the fetch panel. Answers are
								never shown again.
							</p>
							{#each SBI_QUESTIONS as [k, q] (k)}
								<label>
									<span class="q">{q}{#if saved.includes(k) && !forget[k]} <b class="saved">Saved</b>{/if}</span>
									{#if forget[k]}
										<span class="muted small">Will be forgotten. <button type="button" class="link" onclick={() => (forget[k] = false)}>Keep it</button></span>
									{:else}
										<span class="row">
											<input
												type="password"
												bind:value={answers[k]}
												autocomplete="off"
												maxlength="100"
												placeholder={saved.includes(k) ? 'Type to replace' : 'Answer'}
											/>
											{#if saved.includes(k)}<button type="button" class="link" onclick={() => ((forget[k] = true), (answers[k] = ''))}>Forget</button>{/if}
										</span>
									{/if}
								</label>
							{/each}
						</details>
					{/if}
				{:else if formBank.login === 'qr'}
					<p class="muted">
						{formBank.name} logs in with a QR code. When you fetch, Pennywise shows the code; scan it with the
						{formBank.name} app. Pennywise keeps no {formBank.name} password.
					</p>
				{:else}
					<p class="muted">
						On the first fetch you sign in on INDmoney's own page and paste back the address it ends on.
						Pennywise keeps no INDmoney password.
					</p>
				{/if}
				{#if error}<div class="error" role="alert">{error}</div>{/if}
				<div class="row">
					{#if adding}
						<button
							class="primary"
							type="submit"
							disabled={busy || (formBank.login === 'password' && (!username.trim() || !password))}
						>
							{busy ? 'Saving…' : `Add ${formBank.name}`}
						</button>
						<button type="button" onclick={() => (picked = null)}>Other bank</button>
					{:else if formBank.login === 'password'}
						<button class="primary" type="submit" disabled={busy || !username.trim() || !password}>
							{busy ? 'Saving…' : 'Save'}
						</button>
					{/if}
					{#if login}
						<button type="button" class="danger" onclick={() => remove(login as Bank)}>
							{confirming ? 'Remove: accounts and payments stay' : 'Remove bank'}
						</button>
					{/if}
				</div>
			</form>
		{/if}
	</Sheet>
{/if}

<style>
	.title h1 {
		margin: 0;
	}
	.lead {
		margin-top: var(--s-2);
		max-width: 60ch;
	}
	.banks {
		list-style: none;
		margin: var(--s-2) 0 0;
		padding: 0;
	}
	.banks > li {
		padding: var(--s-4) 0;
		border-bottom: 1px solid var(--line);
	}
	.bank {
		display: flex;
		align-items: center;
		gap: var(--s-3);
	}
	.ring {
		flex: none;
		display: grid;
		place-items: center;
		width: 44px;
		height: 44px;
		border-radius: 50%;
		/* The marks keep the banks' own colours, so they sit on white. */
		background: #fff;
		box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--fg) 12%, transparent);
	}
	.info {
		flex: 1;
		min-width: 0;
		display: grid;
	}
	.info strong {
		font-size: var(--t-row);
	}
	.accts {
		margin: var(--s-2) 0 0 56px;
		padding: 0;
		list-style: none;
	}
	.foot {
		margin: var(--s-1) 0 0 56px;
	}
	.foot .link {
		margin-left: calc(-1 * var(--s-2));
	}
	.picker {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: var(--s-2);
	}
	.pick {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		justify-content: flex-start;
		width: 100%;
		min-height: 60px;
		text-align: left;
		background: var(--surface);
		border-radius: var(--radius);
		padding: var(--s-2) var(--s-3);
	}
	.secq summary {
		cursor: pointer;
		font-weight: 600;
		padding: 6px 0;
	}
	.secq label {
		display: grid;
		gap: 4px;
		margin-top: 10px;
	}
	.secq .row {
		display: flex;
		gap: 8px;
		align-items: center;
	}
	.secq .row input {
		flex: 1;
	}
	.secq .saved {
		font-size: var(--t-xs, 11px);
		color: var(--good, #5c9);
		margin-left: 4px;
	}
</style>
