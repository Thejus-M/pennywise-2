<script lang="ts">
	import { goto } from '$app/navigation';
	import { api, message } from '#lib/api.ts';
	import { ledger, run, stopLive } from '#lib/ledger.svelte.ts';
	import { app, signedOut } from '#lib/session.svelte.ts';
	import { setTheme, theme } from '#lib/theme.svelte.ts';
	import { amountsHidden, setAmountsHidden } from '#lib/money.ts';
	import { buzz, hapticsOn, setHaptics } from '#lib/haptics.ts';

	let haptics = $state(hapticsOn());
	const canVibrate = typeof navigator !== 'undefined' && 'vibrate' in navigator;

	const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
	let fy = $state(4);
	let stale = $state(3);
	let guessAuto = $state(true);
	let error = $state('');

	async function load() {
		try {
			const r = await api('/views/settings');
			fy = Number(r.settings.fy_start_month ?? 4);
			stale = Number(r.settings.stale_after_days ?? 3);
			guessAuto = r.settings['guess.auto'] !== false;
		} catch (e) {
			error = message(e);
		}
	}
	$effect(() => {
		void ledger.seq;
		if (!app.locked) load();
	});

	async function setFy(v: number) {
		try {
			await run('setting.set', { key: 'fy_start_month', value: v }, 'Saved');
		} catch (e) {
			error = (e as Error).message;
		}
	}

	async function setStale(v: number) {
		try {
			await run('setting.set', { key: 'stale_after_days', value: v }, 'Saved');
		} catch (e) {
			error = (e as Error).message;
		}
	}

	let scanning = $state(false);
	let found = $state('');
	// Look through payments already saved: new fetches do this on their own.
	async function scan() {
		scanning = true;
		found = '';
		try {
			await run('payee.scan', {});
			const t = (await run('transfer.scan', {})).result as { linked: number; suggested: number } | undefined;
			const r = (await run('refund.scan', {})).result as { suggested: number } | undefined;
			const n = (t?.linked ?? 0) + (t?.suggested ?? 0) + (r?.suggested ?? 0);
			found = n
				? `Found ${t?.linked ?? 0} sure transfers, ${t?.suggested ?? 0} possible transfers and ${r?.suggested ?? 0} possible refunds. Home shows what needs your yes or no.`
				: 'Nothing new found.';
			buzz('success');
		} catch (e) {
			error = (e as Error).message;
			buzz('warn');
		} finally {
			scanning = false;
		}
	}

	async function logout() {
		try {
			await api('/auth/logout', { body: {} });
		} catch {
			/* already logged out */
		}
		stopLive();
		signedOut();
		goto('/login');
	}
</script>

<h1>More</h1>
{#if app.user?.role === 'admin'}
	<a class="admin" href="/admin">
		<span><b>Admin</b><span class="muted">Users, invites and the server</span></span>
		<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg>
	</a>
{/if}

<section class="card stack">
	<h2>Look and feel</h2>
	<div class="seg" role="group" aria-label="Theme">
		<button aria-pressed={theme.value === 'dark'} onclick={() => (setTheme('dark'), buzz('tap'))}>Dark</button>
		<button aria-pressed={theme.value === 'light'} onclick={() => (setTheme('light'), buzz('tap'))}>Light</button>
	</div>
	<div class="seg" role="group" aria-label="Amounts">
		<button aria-pressed={!amountsHidden} onclick={() => amountsHidden && setAmountsHidden(false)}>Show amounts</button>
		<button aria-pressed={amountsHidden} onclick={() => !amountsHidden && setAmountsHidden(true)}>Hide amounts</button>
	</div>
	<p class="muted small">Hide amounts on this device, for when someone looks at your screen. Press H on a keyboard to switch.</p>
	<label class="check">
		<input
			type="checkbox"
			bind:checked={haptics}
			onchange={() => (setHaptics(haptics), buzz('select'))}
		/>
		<span>Vibrate on taps and when a fetch ends</span>
	</label>
	{#if !canVibrate}<p class="muted small">This browser cannot vibrate. Taps still show on screen.</p>{/if}
</section>

<section class="card stack">
	<h2>Money</h2>
	<label>
		Financial year starts in
		<select value={fy} onchange={(e) => setFy(Number((e.target as HTMLSelectElement).value))}>
			{#each MONTHS as m, i (m)}<option value={i + 1}>{m}</option>{/each}
		</select>
	</label>
	<p class="muted small">India's financial year starts in April. Yearly totals use this.</p>
	<label>
		Warn when a bank was not fetched for
		<select value={stale} onchange={(e) => setStale(Number((e.target as HTMLSelectElement).value))}>
			{#each [1, 2, 3, 5, 7, 14, 30] as d (d)}<option value={d}>{d} {d === 1 ? 'day' : 'days'}</option>{/each}
		</select>
	</label>
	<label class="check">
		<input
			type="checkbox"
			checked={guessAuto}
			onchange={(e) => run('setting.set', { key: 'guess.auto', value: e.currentTarget.checked }, 'Saved').catch((x) => (error = (x as Error).message))}
		/>
		Let the local model set categories
	</label>
	<p class="muted small">It runs on this computer after each fetch, for payments no rule covers. Off: its guesses only wait on the Review page.</p>
	<button disabled={scanning} onclick={scan}>{scanning ? 'Looking…' : 'Look for payees, transfers and refunds'}</button>
	<p class="muted small">{found || 'Each fetch does this for new payments. Use this once for payments you already have.'}</p>
	{#if error}<div class="error" role="alert">{error}</div>{/if}
</section>

<section class="card stack">
	<h2>Account</h2>
	<p class="muted small">Logged in as <strong>{app.user?.username}</strong>.</p>
	<a class="nav-row" href="/cards">Card bills <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/plan">Plan: safe to spend, savings, leaks <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/wealth">Wealth: net worth, income tax, tips <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/recurring">Recurring payments <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/envelopes">Envelopes (monthly budget) <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/trips">Trips <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/goods">Items and prices <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/people">People and splits <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/bills">Bills <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/payees">Payees and rules <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/categories">Categories <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<a class="nav-row" href="/security">Password and two-step login <svg class="i" viewBox="0 0 24 24" aria-hidden="true"><path d="M9 6l6 6-6 6" /></svg></a>
	<button onclick={logout}>Log out</button>
</section>

<section class="card stack">
	<h2>About your data</h2>
	<p class="muted small">
		Your payments are in your own encrypted vault. Nobody else on this server, not even the admin,
		can open it. Every change is recorded and can be undone from the payment's history.
	</p>
</section>

<style>
	.admin {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--s-3);
		min-height: 64px;
		padding: 0 var(--s-4);
		margin-bottom: var(--s-4);
		border-radius: var(--radius);
		background: rgb(var(--accent-rgb) / 0.1);
		color: var(--fg);
		text-decoration: none;
	}
	.admin > span {
		display: grid;
		gap: 2px;
	}
	.admin .muted {
		font-size: var(--t-sm);
	}
	.admin svg {
		width: 18px;
		color: var(--accent-ink);
	}
	.check {
		display: flex;
		align-items: center;
		gap: var(--s-2);
		min-height: 44px;
	}
	.nav-row {
		display: flex;
		justify-content: space-between;
		align-items: center;
		min-height: 48px;
		color: var(--fg);
		text-decoration: none;
		border-top: 1px solid var(--line);
	}
	.nav-row svg {
		color: var(--muted);
		width: 18px;
	}
	.nav-row:active {
		background: var(--press);
	}
	h2 {
		font-size: var(--t-md);
		margin: 0;
	}
	.check {
		display: flex;
		align-items: center;
		gap: var(--s-3);
		min-height: 46px;
		color: var(--fg);
		font-weight: 500;
		font-size: var(--t-md);
	}
	.small {
		font-size: var(--t-sm);
		margin: 0;
	}
</style>
