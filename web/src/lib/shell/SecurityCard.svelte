<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	// Settings, Security: the password, two-step codes (TOTP) and the other devices. Talks to the
	// Pennywise 2 auth routes directly.
	import { leaveGuard } from '#lib/leave.ts';
	import Ask from '#lib/ui/Ask.svelte';
	import CodeBoxes from '#lib/ui/CodeBoxes.svelte';
	import SettingRow from '#lib/settings/SettingRow.svelte';
	import { settings } from '#lib/settings/state.svelte.ts';
	import { p2, setCsrf } from '#lib/p2/client.ts';
	import { api } from '#lib/api.ts';
	import { store } from '#lib/store.svelte.ts';
	import * as device from '#lib/device.ts';
	import Segment from '#lib/ui/Segment.svelte';
	import * as autolock from '#lib/autolock.ts';
	import * as finger from '#lib/auth/fingerprint.ts';

	const me = $derived(settings.me);
	const loadMe = settings.loadMe;
	const fail = (e: unknown) => store.toast((e as Error).message, 'debit');


	// ---- password ----
	let pwOpen = $state(false);
	let oldPw = $state('');
	let newPw = $state('');
	let newPw2 = $state('');
	let pwBad = $state('');
	let busy = $state(false);
	async function changePassword() {
		pwBad = newPw.length < 12 ? 'The new password needs 12 characters or more.' : newPw !== newPw2 ? 'The two new passwords are not the same.' : '';
		if (pwBad) return;
		busy = true;
		try {
			await p2('/auth/password', { body: { old: oldPw, new: newPw } });
			const s = await p2('/auth/session');
			setCsrf(s.csrf);
			await device.changePassword(s.username, oldPw, newPw);
			oldPw = newPw = newPw2 = '';
			pwOpen = false;
			const had = finger.forget();
			fingerOn = false;
			store.toast(`Password changed. Other devices are signed out.${had ? ' Turn the fingerprint on again.' : ''}`, 'credit');
		} catch (e) {
			pwBad = (e as Error).message;
		} finally {
			busy = false;
		}
	}

	// ---- fingerprint of this device ----
	let canFinger = $state(false);
	let fingerOn = $state(false);
	let fingerOpen = $state(false);
	let fingerPw = $state('');
	let fingerBad = $state('');
	$effect(() => {
		fingerOn = !!me && !!finger.saved(me.username);
		void finger.possible().then((x) => (canFinger = x));
	});
	async function fingerTurnOn() {
		busy = true;
		fingerBad = '';
		try {
			if (!(await finger.turnOn(me!.username, fingerPw))) return void (fingerBad = 'Not turned on: the finger check was stopped.');
			fingerPw = '';
			fingerOpen = false;
			fingerOn = true;
			store.toast('The fingerprint unlocks the vault on this device.', 'credit');
		} catch (e) {
			fingerBad = (e as Error).message;
		} finally {
			busy = false;
		}
	}
	/** The whole way, as after a lock: the finger, then the server opens the vault with it. */
	async function fingerTest() {
		busy = true;
		fingerSays = '';
		try {
			const r = await finger.unlock(me!.username);
			fingerSays = r === 'open' ? 'It works. This finger check opens the vault.' : r === 'gone' ? 'It does not work any more. Turn it on again.' : r === 'offline' ? 'Pennywise does not answer now. This finger check opens the data saved on this device.' : r === 'nothing' ? 'Pennywise does not answer now. Try again when it is back.' : 'The finger check stopped or took too long. Try again.';
			fingerOn = !!finger.saved(me!.username);
		} catch (e) {
			fingerSays = (e as Error).message;
		} finally {
			busy = false;
		}
	}
	let fingerSays = $state('');
	async function lockHere() {
		autolock.end();
		await autolock.lockNow();
		await device.lock();
		location.href = '/';
	}
	async function logOut() {
		autolock.end();
		// By the bridge: it remembers a log out that the server did not hear.
		const told = api.post('/logout').catch(() => null);
		await device.lock();
		await told;
		location.href = '/';
	}
	async function fingerTurnOff() {
		try {
			await finger.turnOff();
			fingerOn = false;
			store.toast('The fingerprint is off on this device.', 'credit');
		} catch (e) {
			fail(e);
		}
	}

	// ---- after the app is left ----
	const auto = $state(autolock.choice());
	// Turning the fingerprint on or off changes the time that counts when none was picked.
	$effect(() => { void fingerOn; Object.assign(auto, autolock.choice()); });
	function setAuto() {
		autolock.choose(auto.after, auto.how);
		store.toast('Saved for this device.', 'credit');
	}

	// ---- two-step codes ----
	let setup = $state<{ secret: string; uri: string; qr?: { size: number; path: string } } | null>(null);
	let code = $state('');
	let backup = $state<string[] | null>(null);
	leaveGuard(() => !!backup, 'Save the backup codes first: you see them only now. Go again to leave.', 'backup');
	// The key goes into another app, and the backup codes too: coming back must find them here.
	$effect(() => {
		autolock.keepOpen(!!setup || !!backup);
		return () => autolock.keepOpen(false);
	});
	let offOpen = $state(false);
	let offPw = $state('');
	async function totpBegin() {
		try {
			setup = await p2('/auth/totp/begin', { body: {} });
		} catch (e) {
			fail(e);
		}
	}
	let codeBad = $state(false);
	async function totpConfirm(typed: string) {
		codeBad = false;
		try {
			const r = await p2('/auth/totp/confirm', { body: { code: typed } });
			backup = r.backup_codes;
			setup = null;
			await loadMe();
		} catch (e) {
			codeBad = true;
			fail(e);
		}
	}
	async function totpOff() {
		try {
			await p2('/auth/totp/disable', { body: { password: offPw, code: code.trim() } });
			offPw = code = '';
			offOpen = false;
			await loadMe();
			store.toast('Two-step codes are off.', 'credit');
		} catch (e) {
			fail(e);
		}
	}
	async function copyBackup() {
		try {
			await navigator.clipboard.writeText(backup!.join('\n'));
			store.toast('Backup codes copied.', 'credit');
		} catch {
			store.toast('Could not copy. Save them as a file.', 'debit');
		}
	}
	function saveBackup() {
		const a = document.createElement('a');
		a.href = URL.createObjectURL(new Blob([`Pennywise backup codes for ${me?.username ?? ''}. Each one works once.\n\n${backup!.join('\n')}\n`], { type: 'text/plain' }));
		a.download = 'pennywise-backup-codes.txt';
		a.click();
		setTimeout(() => URL.revokeObjectURL(a.href), 1000);
	}

	// ---- devices ----
	async function othersOut() {
		try {
			const n = (await p2('/auth/logout-others', { body: {} })).ended;
			store.toast(n ? `${n} other ${n === 1 ? 'device is' : 'devices are'} signed out.` : 'No other device was signed in.', 'credit');
		} catch (e) {
			fail(e);
		}
	}
</script>

<section class="card">
	<h3>Log in</h3>
	<SettingRow id="password" name="Password" help={me ? `For ${me.username}` : ''}>
		<Button onclick={() => ((pwOpen = !pwOpen), (pwBad = ''))}>{pwOpen ? 'Cancel' : 'Change'}</Button>
	</SettingRow>
	{#if pwOpen}
		<form class="stack" onsubmit={(e) => (e.preventDefault(), changePassword())}>
			<input class="gone" type="text" autocomplete="username" value={me?.username ?? ''} readonly tabindex="-1" aria-hidden="true" />
			<label class="field">Password now<input type="password" autocomplete="current-password" bind:value={oldPw} /></label>
			<label class="field">New password (12 characters or more)<input type="password" autocomplete="new-password" bind:value={newPw} /></label>
			<label class="field">New password again<input type="password" autocomplete="new-password" bind:value={newPw2} /></label>
			{#if pwBad}<p class="bad" role="alert">{pwBad}</p>{/if}
			<p class="help">Every other device signs out. Your recovery code still works.</p>
			<span><Button type="submit" kind="main" {busy} disabled={!oldPw || !newPw || !newPw2}>Change the password</Button></span>
		</form>
	{/if}

	{#if me && (canFinger || fingerOn)}
		<SettingRow id="fingerprint" name="Fingerprint" help={fingerOn ? 'On. Your finger, face or screen lock unlocks the vault on this device.' : 'Unlock the vault with the finger, face or screen lock of this device. A new login still needs the password.'}>
			{#if fingerOn}<Button {busy} onclick={fingerTest}>Test</Button><Ask text="Turn off the fingerprint here?" yes="Turn off" no="Keep it" onyes={fingerTurnOff}>{#snippet children(ask)}<Button onclick={ask}>Turn off</Button>{/snippet}</Ask>{:else}<Button onclick={() => ((fingerOpen = !fingerOpen), (fingerBad = ''))}>{fingerOpen ? 'Cancel' : 'Turn on'}</Button>{/if}
		</SettingRow>
		{#if fingerSays}<p class="says" role="status">{fingerSays}</p>{/if}
		{#if fingerOpen && !fingerOn}
			<form class="stack" onsubmit={(e) => (e.preventDefault(), fingerTurnOn())}>
				<input class="gone" type="text" autocomplete="username" value={me?.username ?? ''} readonly tabindex="-1" aria-hidden="true" />
				<label class="field">Your password, one time<input type="password" autocomplete="current-password" bind:value={fingerPw} /></label>
				{#if fingerBad}<p class="bad" role="alert">{fingerBad}</p>{/if}
				<span><Button type="submit" kind="main" {busy} disabled={!fingerPw}>Use my fingerprint</Button></span>
			</form>
		{/if}
	{/if}

</section>
<section class="card">
	<h3>Lock</h3>
	<SettingRow id="lock-now" name="Lock now" help={fingerOn ? 'Lock: your finger opens it again. Log out: the password is needed once.' : 'Your password opens it again.'}>
		<Button icon="lock" onclick={lockHere}>Lock now</Button><Button kind="quiet" onclick={logOut}>Log out</Button>
	</SettingRow>

	<SettingRow id="auto-lock" name="Lock after leaving the app" help="Closed, or another app or tab in front. Only for this device. While you take a photo or a bank fetch runs, it waits at least 5 minutes.">
		<select class="pick" bind:value={auto.after} onchange={setAuto} aria-label="Lock after leaving the app">
			{#each autolock.AFTER as [n, word] (n)}<option value={n}>{word}</option>{/each}
		</select>
	</SettingRow>
	{#if auto.after >= 0}
		<SettingRow id="auto-how" name="What happens then" help={auto.how === 'out' ? 'The next open needs your username and password.' : fingerOn ? 'The next open needs your fingerprint or your password.' : 'The next open needs your password.'}>
			<Segment label="What happens then" value={auto.how} onpick={(v) => { auto.how = v; setAuto(); }} options={[{ id: 'lock', label: 'Lock' }, { id: 'out', label: 'Log out' }]} />
		</SettingRow>
	{/if}

</section>
<section class="card">
	<h3>More protection</h3>
	<SettingRow id="two-step" name="Two-step codes" help={me?.totp ? 'On. A login also needs a code from your phone.' : 'Off. With it, a login also needs a code from your phone.'}>
		{#if me?.totp}
			<Button onclick={() => (offOpen = !offOpen)}>{offOpen ? 'Cancel' : 'Turn off'}</Button>
		{:else}
			<Button onclick={() => (setup ? (setup = null) : totpBegin())}>{setup ? 'Cancel' : 'Turn on'}</Button>
		{/if}
	</SettingRow>
	{#if setup}
		<div class="stack">
			<p class="help">1. Scan this with an authenticator app (Aegis, Google Authenticator, 1Password). On this phone, open the app or type the key.</p>
			{#if setup.qr}<svg class="qr" viewBox="0 0 {setup.qr.size} {setup.qr.size}" role="img" aria-label="QR code with the key" shape-rendering="crispEdges"><path d={setup.qr.path} /></svg>{/if}
			<label class="field">Key<input class="mono" readonly value={setup.secret} onfocus={(e) => e.currentTarget.select()} /></label>
			<span><Button href={setup.uri}>Open the authenticator app</Button></span>
			<p class="help">2. Type the 6 digits that it shows.</p>
			<CodeBoxes length={6} onfull={totpConfirm} bad={codeBad} label="Code from the app" />
		</div>
	{/if}
	{#if backup}
		<div class="stack">
			<p>Two-step codes are on. Keep these backup codes in a safe place. Each one works once, and you see them only now.</p>
			<pre class="mono codes">{backup.join('\n')}</pre>
			<span class="buttons"><Button onclick={copyBackup}>Copy</Button><Button onclick={saveBackup}>Save as a file</Button><Button kind="main" onclick={() => (backup = null)}>I saved them</Button></span>
		</div>
	{/if}
	{#if offOpen}
		<form class="stack" onsubmit={(e) => (e.preventDefault(), totpOff())}>
			<label class="field">Password<input type="password" autocomplete="current-password" bind:value={offPw} /></label>
			<label class="field">Code or backup code<input autocomplete="one-time-code" autocapitalize="off" bind:value={code} /></label>
			<span><Button type="submit" kind="danger" disabled={!offPw || !code}>Turn off two-step codes</Button></span>
		</form>
	{/if}

	<SettingRow id="devices" name="Other devices" help="Lost a phone, or logged in on a PC that is not yours? This device stays logged in.">
		<Ask text="Sign out every other device?" yes="Sign out" onyes={othersOut}>{#snippet children(ask)}<Button onclick={ask}>Sign out the others</Button>{/snippet}</Ask>
	</SettingRow>
</section>

<style>
	.pick { height: 44px; max-width: 100%; padding: 0 12px; border-radius: var(--r-md); background: var(--surface); border: 1px solid var(--border-normal); color: var(--fg); font-size: 16px; }
	.stack { display: grid; gap: 12px; padding-bottom: 12px; }
	.stack p { margin: 0; font-size: 14px; }
	.bad { color: var(--debit); }
	.says { margin: 0 0 10px; font-size: 14px; font-weight: 600; }
	.gone { position: absolute; width: 1px !important; height: 1px; min-height: 0 !important; opacity: 0; pointer-events: none; }
	.mono { font-family: var(--mono) !important; }
	/* A scanner needs dark on white, in both themes. */
	.qr { width: 200px; height: 200px; padding: 12px; border-radius: var(--r-md); background: #fff; fill: #000; }
	.codes { margin: 0; padding: 12px; border-radius: var(--r-md); background: var(--raised); font-size: 15px; line-height: 1.7; }
</style>
