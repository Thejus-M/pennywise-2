<script lang="ts">
	import { slide } from 'svelte/transition';
	import { glide, quintOut, buzz, hapticsOn } from '#lib/motion.ts';
	import Icon from '#lib/ui/Icon.svelte';
	// Settings: look, banks (fetcher folder, login fields, install), about and
	// the hidden developer switch (7 taps on the version). ROADMAP §3–4.
	import { onMount } from 'svelte';
	import { store } from '#lib/store.svelte.ts';
	import { api } from '#lib/api.ts';
	import { getPref, setPref, setThemeAnimated } from '#lib/prefs.ts';
	import Header from '#lib/sections/Header.svelte';
	import Chip from '#lib/ui/Chip.svelte';
	import BankMark from '#lib/ui/BankMark.svelte';
	import SecurityCard from '#lib/shell/SecurityCard.svelte';

	let theme = $state(getPref('theme'));
	let size = $state(getPref('size'));
	let haptics = $state(hapticsOn() ? '1' : '0');
	const save = (k: string, v: string) => {
		try {
			localStorage.setItem(k, v);
		} catch {
			/* private mode */
		}
	};
	let about = $state<any>(null);
	let dirs = $state<Record<string, string>>({});
	let values = $state<Record<string, Record<string, string>>>({});
	let openBank = $state<string | null>(null);

	// BC8: the calendar feed of due dates.
	let cal = $state<{ enabled: boolean; token: string | null; amounts: boolean } | null>(null);
	const calUrl = $derived(cal?.token ? `${location.origin}/api/v1/calendar.ics?token=${cal.token}` : '');
	async function setCal(body: Record<string, boolean>) {
		try {
			cal = await api.post('/calendar', body);
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	async function copyCal() {
		try {
			await navigator.clipboard.writeText(calUrl);
			store.toast('Feed link copied. Add it in your calendar app as a subscription.', 'credit');
		} catch {
			store.toast('Could not copy. Select the link and copy it.', 'debit');
		}
	}

	onMount(async () => {
		api.get<any>('/calendar').then((c) => (cal = c)).catch(() => null);
		await store.loadBanks();
		for (const b of store.banks) dirs[b.id] = b.dir ?? defaultDir(b.id);
		about = await api.get('/about').catch(() => null);
	});

	function defaultDir(id: string) {
		return `~/Work/${id}-statement-fetcher`;
	}

	async function saveDir(id: string) {
		try {
			await api.post(`/banks/${id}`, { dir: dirs[id] });
			store.toast('Bank saved.', 'credit');
			await store.loadBanks();
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	async function removeBank(id: string) {
		await api.del(`/banks/${id}`).catch((e) => store.toast((e as Error).message, 'debit'));
		await store.loadBanks();
	}
	async function saveEnv(id: string) {
		const v = Object.fromEntries(Object.entries(values[id] ?? {}).filter(([, x]) => x !== undefined));
		try {
			await api.post(`/banks/${id}/env`, { values: v });
			values[id] = {};
			store.toast('Login settings saved.', 'credit');
			await store.loadBanks();
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	async function install(id: string) {
		try {
			store.jobLines = { ...store.jobLines, [`install:${id}`]: [] };
			await api.post(`/banks/${id}/install`);
			await store.loadBanks();
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	function setValue(id: string, key: string, v: string) {
		values[id] = { ...(values[id] ?? {}), [key]: v };
	}

	// ---- developer gesture ---------------------------------------------------
	let taps = 0;
	let tapTimer: ReturnType<typeof setTimeout>;
	async function tapVersion() {
		clearTimeout(tapTimer);
		tapTimer = setTimeout(() => (taps = 0), 5000);
		taps++;
		if (store.developer) {
			if (taps >= 4) store.toast('Developer mode is already on');
			return;
		}
		if (taps >= 4 && taps < 7) store.toast(`${7 - taps} more tap${7 - taps === 1 ? '' : 's'}…`);
		if (taps === 7) {
			taps = 0;
			await setDeveloper(true);
			store.toast('Developer mode on', 'credit');
		}
	}
	async function setDeveloper(on: boolean, modules?: Record<string, boolean>) {
		try {
			const r = await api.post<any>('/developer', modules ? { modules } : { enabled: on });
			store.developer = r.developer;
			store.modules = r.modules ?? {};
			store.refresh(true);
		} catch (e) {
			store.toast((e as Error).message, 'debit');
		}
	}
	async function logout() {
		await api.post('/logout').catch(() => null);
		location.href = '/';
	}
</script>

<main class="page" class:wide={store.wide}>
	{#if !store.wide}<Header back />{/if}
	<h1>Settings</h1>
	<div class="cards">

	<section class="card stagger-in" style="--i: 0">
		<h2>Appearance</h2>
		<div class="line">
			<span class="k">Theme</span>
			<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
				{#each [['system', 'System'], ['dark', 'Dark'], ['light', 'Light']] as [v, l] (v)}
					<Chip active={theme === v} onclick={(e: MouseEvent) => { theme = v; setThemeAnimated(v, e); }}>{l}</Chip>
				{/each}
			</div>
		</div>
		<div class="line">
			<span class="k">Text size</span>
			<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
				{#each [['s', 'Small'], ['m', 'Normal'], ['l', 'Large']] as [v, l] (v)}
					<Chip active={size === v} onclick={() => { size = v; setPref('size', v); }}>{l}</Chip>
				{/each}
			</div>
		</div>
		<div class="line">
			<span class="k">Vibration on taps</span>
			<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
				{#each [['1', 'On'], ['0', 'Off']] as [v, l] (v)}
					<Chip active={haptics === v} onclick={() => { haptics = v; save('pw.haptics', v); if (v === '1') buzz('success'); }}>{l}</Chip>
				{/each}
			</div>
		</div>
		<div class="line">
			<span class="k">Bank is stale after</span>
			<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
				{#each [[24, '1 day'], [48, '2 days'], [96, '4 days'], [168, '1 week']] as [v, l] (v)}
					<Chip active={store.staleHours === v} onclick={() => store.setStaleHours(Number(v))}>{l}</Chip>
				{/each}
			</div>
		</div>
	</section>

	<section class="card stagger-in" style="--i: 1">
		<h2>Banks</h2>
		<p class="cap dim1">pennywise runs the bank fetchers on this PC. Logins stay in each fetcher's <code>.env</code> file (mode 600) and are never sent back to this page.</p>
		<ul class="banks">
			{#each store.banks as b (b.id)}
				{@const job = store.jobLines[`install:${b.id}`] ?? []}
				<li>
					<button class="bank-head" aria-expanded={openBank === b.id} onclick={() => (openBank = openBank === b.id ? null : b.id)}>
						<BankMark bank={b.txdb} size={16} />
						<span class="b">{b.label}</span>
						<span class="cap state" class:credit={b.installed} class:dim2={!b.installed}>
							{!b.configured ? 'not set up' : !b.dirOk ? 'folder not found' : !b.installed ? 'not installed' : b.login === 'qr' ? 'ready · QR login' : 'ready · OTP login'}
						</span>
						<span class="dim2"><Icon name={openBank === b.id ? 'down' : 'right'} size={16} /></span>
					</button>
					{#if openBank === b.id}
						<div class="bank-body" transition:slide={{ duration: 280, easing: quintOut }}>
							<label class="field">
								<span class="label">Fetcher folder</span>
								<span class="row-input">
									<input bind:value={dirs[b.id]} spellcheck="false" />
									<button class="btn" onclick={() => saveDir(b.id)}>{b.configured ? 'Save' : 'Add bank'}</button>
								</span>
								<span class="cap dim3">The folder that holds <code>src/main.py</code>, for example {defaultDir(b.id)}.</span>
							</label>

							{#if b.configured}
								{#if b.env.length > 0}
									<div class="field">
										<span class="label">Login</span>
										{#each b.env as f (f.key)}
											<label class="env">
												<span class="cap">{f.label}{f.required ? '' : ''}</span>
												<input
													type={f.secret ? 'password' : 'text'}
													placeholder={f.saved ? (f.secret ? '•••• saved' : '') : f.required ? 'required' : 'optional'}
													value={values[b.id]?.[f.key] ?? (f.secret ? '' : (f.value ?? ''))}
													oninput={(e) => setValue(b.id, f.key, (e.currentTarget as HTMLInputElement).value)}
													autocomplete="off"
													spellcheck="false"
												/>
											</label>
										{/each}
										<button class="btn primary" disabled={!values[b.id] || Object.keys(values[b.id]).length === 0} onclick={() => saveEnv(b.id)}>Save login</button>
									</div>
								{:else}
									<p class="cap dim1">{b.label} logs in with a QR scan in its app. Nothing to type here.</p>
								{/if}

								<div class="field">
									<span class="label">Install</span>
									<p class="cap dim1">Creates <code>.venv</code> with uv, installs the requirements and the Playwright Chromium.</p>
									<span class="buttons">
										<button class="btn" disabled={b.installing} onclick={() => install(b.id)}>{b.installing ? 'Installing…' : b.installed ? 'Reinstall' : 'Install'}</button>
										{#if b.installed}<button class="btn" disabled={!!store.running} onclick={() => store.startFetch(b.id)}>Test fetch</button>{/if}
										<button class="btn quiet" onclick={() => removeBank(b.id)}>Remove from pennywise</button>
									</span>
									{#if job.length > 0}
										<pre class="log" aria-live="polite">{job.slice(-40).join('\n')}</pre>
									{/if}
								</div>
							{/if}
						</div>
					{/if}
				</li>
			{/each}
		</ul>
	</section>

	<section class="card stagger-in" style="--i: 2">
		<h2>Calendar feed</h2>
		<p class="cap dim1">Card due dates as a calendar your phone or desktop calendar can subscribe to, with a reminder the day before. A secret link guards it.</p>
		{#if cal}
			<div class="line">
				<span class="k">Feed</span>
				<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
					<Chip active={cal.enabled} onclick={() => setCal({ enabled: !cal!.enabled })}>{cal.enabled ? 'On' : 'Off'}</Chip>
				</div>
			</div>
			{#if cal.enabled}
				<div class="line">
					<span class="k">Amounts in events</span>
					<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
						<Chip active={cal.amounts} onclick={() => setCal({ amounts: !cal!.amounts })}>{cal.amounts ? 'Shown' : 'Hidden'}</Chip>
					</div>
				</div>
				<input class="feed" readonly value={calUrl} onfocus={(e) => (e.currentTarget as HTMLInputElement).select()} aria-label="Calendar feed link" />
				<div class="wrap" use:glide={{ active: '.chip.active', bg: 'var(--chip-active)', radius: '999px' }}>
					<button class="btn" onclick={copyCal}>Copy link</button>
					<a class="btn ghost" href={calUrl.replace(/^https?:/, 'webcal:')}>Open in calendar</a>
					<button class="btn quiet" onclick={() => confirm('Make a new link? Calendars that use the old link stop getting updates.') && setCal({ rotate: true })}>New link</button>
				</div>
				<p class="cap dim3">The calendar app must reach this PC (same Wi-Fi, or Tailscale) to refresh. It gets new dates while pennywise is unlocked; when locked, it keeps the last ones.</p>
			{/if}
		{/if}
	</section>

	<SecurityCard i={3} />

	{#if store.developer}
		<section class="card stagger-in" style="--i: 3">
			<h2>Developer</h2>
			<p class="cap dim1">Personal features for the owner's own setup. They stay hidden for everyone else.</p>
			<div class="line">
				<span class="k">Cashew sync</span>
				<Chip active={!!store.modules.cashew} onclick={() => setDeveloper(true, { cashew: !store.modules.cashew })}>
					{store.modules.cashew ? 'On' : 'Off'}
				</Chip>
			</div>
			<p class="cap dim3">The Cashew sync screens arrive in a later phase. Turning it on now keeps the Cashew fields in the data.</p>
			<button class="btn quiet" onclick={() => setDeveloper(false)}>Turn off developer mode</button>
		</section>
	{/if}

	<section class="card stagger-in" style="--i: 4">
		<h2>About</h2>
		<button class="version hit" onclick={tapVersion}>
			pennywise {about?.version ?? ''}{about?.schema ? ` · schema v${about.schema}` : ''}
		</button>
		{#if about?.dataFolder}<p class="cap dim2">Data folder: <code>{about.dataFolder}</code></p>{/if}
		<h3 class="sub-h">What leaves this PC</h3>
		<ul class="out cap">
			<li><b>Bank fetchers.</b> When you press Fetch, the fetcher opens your bank's own website ({store.banks.filter((b: any) => b.configured).map((b: any) => b.label).join(', ') || 'none set up'}) in a browser on this PC. Nothing else is sent to the bank.</li>
			<li><b>Receipt reader.</b> {about?.reader ? 'Reads photos with a model on this PC (127.0.0.1). The photos stay here.' : 'Not set up. When set up, it reads photos with a model on this PC.'}</li>
			{#if store.developer && store.modules.cashew}<li><b>Cashew sync (developer).</b> Opens the Cashew web app (cashewapp.web.app) in your browser, with the rows to add in the link.</li>{/if}
			<li><b>pennywise itself.</b> No telemetry, no update checks, no ads, no outside fonts. Your phone talks only to this PC.</li>
			{#if cal?.enabled}<li><b>Calendar feed.</b> Your calendar app fetches due dates from this PC{cal.amounts ? ', with amounts' : ', without amounts'}.</li>{/if}
		</ul>
		<button class="btn" onclick={logout}>Log out</button>
	</section>
	</div>
</main>

<style>
	.page {
		width: min(100%, 560px);
		margin: 0 auto;
		padding: 12px 12px 64px;
		display: grid;
		gap: 16px;
	}
	.page.wide {
		width: 100%;
		margin: 0 auto;
		max-width: var(--page-max);
		padding: 24px 28px 64px;
	}
	h1 {
		margin: 0;
		font-size: var(--t-xl);
	}
	.cards {
		display: grid;
		gap: 16px;
		align-items: start;
	}
	.page.wide .cards {
		grid-template-columns: minmax(0, 1.3fr) minmax(0, 1fr);
	}
	/* Banks fills the left column; Appearance, Developer and About stack
	   on the right. */
	.page.wide .cards > :global(section:nth-child(2)) {
		grid-column: 1;
		grid-row: 1 / span 4;
	}
	.page.wide .cards > :global(section:not(:nth-child(2))) {
		grid-column: 2;
	}
	section {
		display: grid;
		gap: 12px;
	}
	h2 {
		margin: 0;
		font-size: var(--t-md);
		font-weight: 700;
	}
	section > p {
		margin: 0;
		font-size: 14px;
		color: var(--dim-2);
	}
	.line {
		display: flex;
		align-items: center;
		gap: 12px;
		flex-wrap: wrap;
	}
	.k {
		width: 90px;
		font-size: 14px;
		color: var(--dim-1);
	}
	.wrap {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
	}
	code {
		font-family: var(--mono);
		font-size: 13px;
		color: var(--fg);
		overflow-wrap: anywhere;
	}
	.banks {
		list-style: none;
		margin: 0;
		padding: 0;
		display: grid;
		gap: 4px;
	}
	.bank-head {
		width: 100%;
		display: flex;
		align-items: center;
		gap: 12px;
		min-height: 52px;
		padding: 0 10px;
		border-radius: var(--r-lg);
		text-align: left;
		font-size: 15px;
	}
	.bank-head:hover {
		background: var(--fill-hover);
	}
	.state {
		flex: 1;
		text-align: right;
		font-size: 13px;
	}
	.bank-body {
		display: grid;
		gap: 16px;
		padding: 8px 10px 16px 42px;
	}
	.field {
		display: grid;
		gap: 6px;
	}
	.field p {
		margin: 0;
		font-size: 13px;
		color: var(--dim-2);
	}
	.label {
		font-size: 12px;
		font-weight: 700;
		letter-spacing: 0.04em;
		color: var(--dim-3);
	}
	.row-input {
		display: flex;
		gap: 8px;
	}
	input {
		flex: 1;
		min-width: 0;
		height: 42px;
		padding: 0 14px;
		border-radius: var(--r-lg);
		background: var(--raised);
		border: 1px solid transparent;
		font-size: 14px;
	}
	input:focus {
		border-color: var(--accent);
	}
	input::placeholder {
		color: var(--dim-4);
	}
	.env {
		display: grid;
		gap: 4px;
		font-size: 13px;
		color: var(--dim-1);
	}
	.buttons {
		display: flex;
		flex-wrap: wrap;
		gap: 8px;
	}
	.btn {
		min-height: 40px;
		padding: 0 16px;
		border-radius: var(--r-lg);
		font-size: 14px;
		font-weight: 700;
		background: var(--chip);
		white-space: nowrap;
		justify-self: start;
	}
	.btn:hover:not(:disabled) {
		background: var(--chip-hover);
	}
	.btn:disabled {
		opacity: 0.45;
	}
	.btn.primary {
		color: var(--accent-text);
		background: var(--accent-container);
	}
	.btn.quiet {
		background: none;
		color: var(--dim-1);
	}
	.log {
		margin: 0;
		max-height: 220px;
		overflow: auto;
		padding: 12px;
		border-radius: var(--r-lg);
		background: var(--sunken);
		font-family: var(--mono);
		font-size: 12px;
		white-space: pre-wrap;
		color: var(--dim-1);
	}
	.version {
		justify-self: start;
		font-size: 14px;
		color: var(--dim-1);
		user-select: none;
		-webkit-user-select: none;
	}
	@media (max-width: 639px) {
		.bank-body {
			padding-left: 10px;
		}
	}
	.feed {
		width: 100%;
		min-height: 40px;
		padding: 0 12px;
		border-radius: var(--r-md);
		background: var(--raised);
		border: 1px solid var(--sep);
		font-family: var(--mono);
		font-size: 12px;
		margin: 8px 0;
	}
	.sub-h {
		margin: 16px 0 6px;
		font-size: 13px;
	}
	.out {
		margin: 0 0 12px;
		padding-left: 18px;
		display: grid;
		gap: 6px;
	}
</style>
