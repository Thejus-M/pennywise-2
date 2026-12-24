<script lang="ts">
	import { day, moment } from '#lib/format.ts';
	import Button from '#lib/ui/Button.svelte';
	// Settings → Banks for Pennywise 2: add a bank, save or change its login
	// (kept encrypted in your vault), test a fetch, remove it. Talks to
	// /api/v1/banks directly (crates/server/src/api.rs bank_*).
	import { onMount } from 'svelte';
	import { p2 } from '#lib/p2/client.ts';
	import { invalidate } from '#lib/p2/bridge.ts';
	import { store } from '#lib/store.svelte.ts';
	import BankMark from '#lib/ui/BankMark.svelte';
	import Chip from '#lib/ui/Chip.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Menu from '#lib/ui/Menu.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import SettingRow from '#lib/settings/SettingRow.svelte';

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

	let banks = $state<any[] | null>(null);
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
	let shown = $state(false); // the password in plain letters
	let changing = $state(false); // the form of a login that is saved already
	const NEEDS = 'needs a login';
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
	const logText = (l: any) =>
		[
			`${l.full ? 'Fetch all' : 'New only'} · ${l.outcome} · ${moment(l.started_at)}`,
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
		shown = changing = false;
		answers = {};
		paste = true;
	}
	async function setOption(b: any, key: 'otp_clipboard' | 'card_fetch', on: boolean) {
		try {
			await p2(`/banks/${b.id}/options`, { body: { [key]: on } });
			b[key] = on;
			if (key === 'card_fetch') await store.loadBanks();
		} catch (e) {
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
	async function remove(b: any) {
		try {
			await p2(`/banks/${b.id}/remove`, { body: {} });
			open = null;
			await changed();
			store.toast(`${b.label || NAMES[b.bank]} removed. Its accounts and payments stay.`, 'credit');
		} catch (e) {
			fail(e);
		}
	}
	const stateText = (b: any) => (needsLogin(b.bank) ? (b.has_login ? 'OTP login' : NEEDS) : b.bank === 'indmoney' ? 'signs in on its page' : !b.login_saved ? 'QR login' : b.bank === 'icici' ? 'saved login' : 'OTP login');
	const hasLogin = (b: any) => b.has_login || b.login_saved;
	const how = (b: any) => {
		const n = NAMES[b.bank];
		if (needsLogin(b.bank)) return '';
		if (!OPTIONAL.includes(b.bank)) return `You sign in on the page of ${n} when you fetch. Nothing to type here.`;
		if (b.login_saved) return b.bank === 'icici' ? 'ICICI logs in with the saved login. If it asks for an OTP or a CAPTCHA, you scan a QR code instead.' : `${n} logs in with the saved login and an SMS OTP.`;
		return `You scan a QR code in the ${n} app when you fetch. Save a login to use a password ${b.bank === 'icici' ? 'instead' : 'and an SMS OTP instead'}.`;
	};
	const canFetch = (b: any) => !store.running && !store.offline && (!needsLogin(b.bank) || b.has_login);
</script>

<section class="card">
	<p class="help">Pennywise reads your bank's own website, on this PC, only when you press Fetch. A login is kept encrypted in your vault and never comes back to this page.</p>
	{#if notLoaded && !banks}
		<EmptyState error title="Your banks did not load" text="They are safe on the server."><Button onclick={load}>Try again</Button></EmptyState>
	{:else if !banks}
		<Skeleton kind="rows" rows={3} />
	{:else if !banks.length && !adding}
		<EmptyState title="No bank yet" text="Add one to see your payments." />
	{:else if banks.length}
		<ul class="banks">
			{#each banks as b (b.id)}
				<li>
					<button class="bank-head" aria-expanded={open === b.id} onclick={() => ((open = open === b.id ? null : b.id), (logOpen = null), reset())}>
						<BankMark bank={NAMES[b.bank] ?? b.bank} size={22} />
						<span class="b">{b.label || NAMES[b.bank]}</span>
						<span class="state" class:ask={stateText(b) === NEEDS}>{stateText(b)}</span>
						<span class="chev" class:open={open === b.id}><Icon name="down" size={16} /></span>
					</button>
					{#if open === b.id}
						<div class="bank-body">
							{#if how(b)}<p class="help">{how(b)}</p>{/if}
							{#if needsLogin(b.bank) || OPTIONAL.includes(b.bank)}
								{#if hasLogin(b) && !changing}
									<SettingRow name="Login" help="Saved"><Button onclick={() => (changing = true)}>Change</Button></SettingRow>
								{:else if !needsLogin(b.bank) && !changing}
									<span><Button onclick={() => (changing = true)}>Save a login</Button></span>
								{:else}
									<form class="stack" onsubmit={(e) => (e.preventDefault(), saveLogin(b))}>
										{@render login(b.bank)}
										{#if b.bank === 'sbi'}{@render sbiAnswers(b.answers_saved ?? [])}{/if}
										<span class="buttons">
											<Button type="submit" kind="main" {busy} disabled={!user || !pass}>Save the login</Button>
											{#if changing}<Button kind="quiet" onclick={reset}>Cancel</Button>{/if}
										</span>
									</form>
								{/if}
							{/if}
							{#if needsLogin(b.bank) && canPaste}{@render pasteBox(b.otp_clipboard !== false, (on) => setOption(b, 'otp_clipboard', on))}{/if}
							{#if typeof b.card_fetch === 'boolean'}
								<Switch label="Read the credit card too" hint="After the savings account, {NAMES[b.bank]} opens in this PC's browser. You log in and scroll the payments; Pennywise reads them." checked={b.card_fetch} onchange={(on) => setOption(b, 'card_fetch', on)} />
							{/if}
							<div class="buttons">
								<Button kind={canFetch(b) ? 'tonal' : 'normal'} disabled={!canFetch(b)} onclick={() => store.startFetch(b.id)}>Fetch new</Button>
								<Button disabled={!canFetch(b)} onclick={() => store.startFetch(b.id, true)}>Fetch all history</Button>
								<Button pressed={logOpen === b.id} onclick={() => toggleLog(b)}>Fetch log</Button>
								<Menu label="More for {b.label || NAMES[b.bank]}" items={[{ icon: 'trash', label: 'Remove the bank', ask: 'Remove it and forget its login? Its payments stay.', danger: true, run: () => remove(b) }]} />
							</div>
							<p class="help">All history is slow. You need it only once.</p>
							{#if logOpen === b.id}
								<div class="logs">
									{#if logs.length === 0}<p class="help">No fetch is kept yet. Press Fetch new; its log shows here.</p>{/if}
									{#each logs as l (l.seq)}
										<details open={l.seq === logSeq}>
											<summary>
												<b>{l.full ? 'Fetch all' : 'New only'}</b> · {l.outcome} · {moment(l.started_at)}
												{#if l.result}· {l.result.lines} read · {l.result.added} new · {l.result.matched} already saved{#if l.result.held} · <span class="debit">{l.result.held} need review</span>{/if}{/if}
											</summary>
											{#if l.error}<p class="help debit">{l.error}</p>{/if}
											{#each l.result?.accounts ?? [] as a (a.name)}
												<p class="help">{a.name}: {a.read} read · {a.new} new · {a.already_saved} already saved · {a.held} held{a.from ? ` · ${day(a.from)} to ${day(a.to)}` : ''}{a.skipped ? ' · skipped (page blank)' : ''}</p>
											{/each}
											{#each l.warnings ?? [] as w, wi (wi)}<p class="help debit">{w}</p>{/each}
											<pre class="steps">{(l.steps ?? []).join('\n')}</pre>
											<Button kind="quiet" small onclick={() => copyLog(l)}>Copy the log</Button>
										</details>
									{/each}
								</div>
							{/if}
						</div>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}

	<div id="add-bank">
		{#if adding}
			<form class="stack" onsubmit={(e) => (e.preventDefault(), add())}>
				<h3>Add a bank</h3>
				<div class="buttons" role="group" aria-label="Bank">
					{#each Object.entries(NAMES) as [k, n] (k)}<Chip active={newBank === k} onclick={() => ((newBank = k), (user = pass = ''), (answers = {}))}><BankMark bank={n} size={16} /> {n}</Chip>{/each}
				</div>
				{#if needsLogin(newBank)}
					{@render login(newBank)}
					{#if newBank === 'sbi'}{@render sbiAnswers([])}{/if}
					{#if canPaste}{@render pasteBox(paste, (on) => (paste = on))}{/if}
				{:else}
					<p class="help">{NAMES[newBank]} needs no saved login: {newBank === 'indmoney' ? 'you sign in on its page' : 'you scan a QR code in its app'} when you fetch.</p>
				{/if}
				<label class="field">Your name for it (optional)<input bind:value={label} placeholder="SBI salary" /></label>
				<span class="buttons">
					<Button type="submit" kind="main" {busy} disabled={needsLogin(newBank) && (!user || !pass)}>Add {NAMES[newBank]}</Button>
					<Button kind="quiet" onclick={() => ((adding = false), reset())}>Cancel</Button>
				</span>
			</form>
		{:else if banks}
			<Button kind={banks.length ? 'normal' : 'main'} icon="plus" onclick={() => ((adding = true), (open = null), reset())}>Add a bank</Button>
		{/if}
	</div>
</section>
<section class="card">
	<SettingRow id="fetch-after" name="Tell me to fetch after" help="A bank that was not read for this long gets a grey dot.">
		<Segment label="Tell me to fetch after" value={String(store.staleHours)} onpick={(v) => store.setStaleHours(Number(v))} options={[{ id: '24', label: '1 day' }, { id: '48', label: '2 days' }, { id: '96', label: '4 days' }, { id: '168', label: 'A week' }]} />
	</SettingRow>
</section>

{#snippet login(bank: string)}
	<label class="field">{bank === 'icici' || needsLogin(bank) ? 'User ID' : 'Customer ID'}<input bind:value={user} autocomplete="off" autocapitalize="off" spellcheck="false" /></label>
	<label class="field">Password
		<span class="pass"><input type={shown ? 'text' : 'password'} bind:value={pass} autocomplete="new-password" autocapitalize="off" spellcheck="false" /><button type="button" class="hit" aria-label={shown ? 'Hide the password' : 'Show the password'} onclick={() => (shown = !shown)}><Icon name={shown ? 'eyeoff' : 'eye'} size={18} /></button></span>
	</label>
{/snippet}

{#snippet pasteBox(on: boolean, set: (on: boolean) => void)}
	<Switch label="Paste the OTP from this PC's clipboard" hint="When the bank asks for a code and one of the right length is copied here, it is sent by itself." checked={on} onchange={set} />
{/snippet}

{#snippet sbiAnswers(saved: string[])}
	<details>
		<summary>SBI security answers (optional){saved.length ? ` · ${saved.length} saved` : ''}</summary>
		<p class="help">SBI sometimes asks one of the 3 questions you picked. Fill in yours so the fetch can answer. Leave the others empty.</p>
		{#each QUESTIONS as [k, q] (k)}
			<label class="field">{q}{saved.includes(k) ? ' · saved' : ''}<input type="password" autocomplete="off" value={answers[k] ?? ''} oninput={(e) => (answers[k] = e.currentTarget.value)} /></label>
		{/each}
	</details>
{/snippet}

<style>
	.banks { list-style: none; margin: 0; padding: 0; display: grid; }
	.banks li + li { border-top: 1px solid var(--sep); }
	.bank-head { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 52px; text-align: left; }
	.b { flex: 1; min-width: 0; font-size: 15px; font-weight: 600; overflow-wrap: anywhere; }
	.state { font-size: 13px; color: var(--dim-2); }
	.state.ask { color: var(--pending); font-weight: 600; }
	.chev { color: var(--dim-2); transition: rotate var(--t-fast) var(--ease-out); }
	.chev.open { rotate: 180deg; }
	.bank-body { display: grid; gap: 12px; padding: 4px 0 16px; }
	.stack { display: grid; gap: 12px; }
	.stack h3 { margin: 0; }
	.pass { position: relative; display: block; }
	.pass input { padding-right: 48px !important; }
	.pass button { position: absolute; right: 0; top: 0; width: 44px; height: 44px; display: grid; place-items: center; color: var(--dim-2); }
	summary { min-height: 32px; font-size: 13px; line-height: 1.6; cursor: pointer; }
	details { display: grid; gap: 8px; }
	details .field { margin-top: 10px; }
	.logs { display: grid; gap: 8px; min-width: 0; }
	.steps { max-height: 220px; overflow: auto; margin: 6px 0; font-size: 12px; white-space: pre-wrap; overflow-wrap: anywhere; }
	.debit { color: var(--debit); }
	@media (prefers-reduced-motion: reduce) { .chev { transition: none; } }
</style>
