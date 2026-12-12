<script lang="ts">
	import { api, message, setCsrf } from '#lib/api.ts';
	import { app, refresh } from '#lib/session.svelte.ts';
	import { device, turnOff, turnOn } from '#lib/passcode.ts';

	// Passcode on this device
	let hasCode = $state(!!device(app.user?.username));
	let pcPw = $state('');
	let pc1 = $state('');
	let pc2 = $state('');
	let pcMsg = $state('');
	let pcErr = $state('');
	const digits = (v: string) => /^\d{6}$/.test(v);

	async function passcodeOn(e: SubmitEvent) {
		e.preventDefault();
		pcMsg = pcErr = '';
		if (!digits(pc1)) return void (pcErr = 'The passcode is 6 digits.');
		if (pc1 !== pc2) return void (pcErr = 'The two passcodes are not the same.');
		try {
			await turnOn(app.user!.username, pcPw, pc1);
			pcPw = pc1 = pc2 = '';
			hasCode = true;
			pcMsg = 'Passcode on. This device now unlocks with the 6 digits.';
		} catch (err) {
			pcErr = message(err);
		}
	}

	async function passcodeOff() {
		await turnOff(app.user!.username);
		hasCode = false;
		pcMsg = 'Passcode off on this device.';
	}

	// Password change
	let oldPw = $state('');
	let newPw = $state('');
	let newPw2 = $state('');
	let pwMsg = $state('');
	let pwErr = $state('');

	async function changePassword(e: SubmitEvent) {
		e.preventDefault();
		pwMsg = pwErr = '';
		if (newPw !== newPw2) {
			pwErr = 'The two new passwords are not the same.';
			return;
		}
		try {
			const r = await api('/auth/password', { body: { old: oldPw, new: newPw }, quiet: true });
			setCsrf(r.csrf);
			oldPw = newPw = newPw2 = '';
			pwMsg = 'Password changed. Every other device was logged out.';
		} catch (err) {
			pwErr = message(err);
		}
	}

	// Two-step login (TOTP)
	let secret = $state('');
	let uri = $state('');
	let code = $state('');
	let backup = $state<string[]>([]);
	let tErr = $state('');
	let offPw = $state('');
	let offCode = $state('');

	async function begin() {
		tErr = '';
		try {
			const r = await api('/auth/totp/begin', { body: {} });
			secret = r.secret;
			uri = r.uri;
		} catch (err) {
			tErr = message(err);
		}
	}

	async function confirmTotp(e: SubmitEvent) {
		e.preventDefault();
		tErr = '';
		try {
			const r = await api('/auth/totp/confirm', { body: { code } });
			backup = r.backup_codes;
			secret = uri = code = '';
			await refresh();
		} catch (err) {
			tErr = message(err);
		}
	}

	async function disable(e: SubmitEvent) {
		e.preventDefault();
		tErr = '';
		try {
			await api('/auth/totp/disable', { body: { password: offPw, code: offCode }, quiet: true });
			offPw = offCode = '';
			backup = [];
			await refresh();
		} catch (err) {
			tErr = message(err);
		}
	}

	const grouped = $derived(secret.replace(/(.{4})/g, '$1 ').trim());
</script>

<h1>Security</h1>

<section class="card stack">
	<h2>Passcode on this device</h2>
	<p class="muted small">
		Unlock with 6 digits in place of the password, on this device only. The digits work only
		together with a key kept in this browser. After 5 wrong passcodes, the password is needed
		again. Changing the password turns every passcode off.
	</p>
	{#if hasCode}
		<div class="ok" role="status">{pcMsg || 'The passcode is on for this device.'}</div>
		<button onclick={passcodeOff}>Turn the passcode off</button>
	{:else}
		<form class="stack" onsubmit={passcodeOn}>
			<label>
				Password
				<input type="password" bind:value={pcPw} autocomplete="current-password" />
			</label>
			<label>
				New passcode (6 digits)
				<input type="password" inputmode="numeric" maxlength="6" bind:value={pc1} autocomplete="off" />
			</label>
			<label>
				Passcode again
				<input type="password" inputmode="numeric" maxlength="6" bind:value={pc2} autocomplete="off" />
			</label>
			{#if pcErr}<div class="error" role="alert">{pcErr}</div>{/if}
			{#if pcMsg}<div class="ok" role="status">{pcMsg}</div>{/if}
			<button class="primary" type="submit" disabled={!pcPw || !pc1 || !pc2}>Turn the passcode on</button>
		</form>
	{/if}
</section>

<section class="card stack">
	<h2>Change password</h2>
	<form class="stack" onsubmit={changePassword}>
		<label>
			Current password
			<input type="password" bind:value={oldPw} autocomplete="current-password" />
		</label>
		<label>
			New password (12 or more characters)
			<input type="password" bind:value={newPw} autocomplete="new-password" />
		</label>
		<label>
			New password again
			<input type="password" bind:value={newPw2} autocomplete="new-password" />
		</label>
		{#if pwErr}<div class="error" role="alert">{pwErr}</div>{/if}
		{#if pwMsg}<div class="ok" role="status">{pwMsg}</div>{/if}
		<button class="primary" type="submit" disabled={!oldPw || !newPw}>Change password</button>
	</form>
</section>

<section class="card stack">
	<h2>Two-step login <span class="tag">Optional</span></h2>
	{#if backup.length}
		<div class="ok">Two-step login is on.</div>
		<p>
			Save these backup codes. Each works once if you lose your phone. They are shown only now.
		</p>
		<div class="code-box">{backup.join('  ')}</div>
	{:else if app.user?.totp}
		<p>Two-step login is <strong>on</strong>. To turn it off, confirm your password and a code.</p>
		<form class="stack" onsubmit={disable}>
			<label>
				Password
				<input type="password" bind:value={offPw} autocomplete="current-password" />
			</label>
			<label>
				Code (or a backup code)
				<input bind:value={offCode} autocomplete="one-time-code" />
			</label>
			<button class="danger" type="submit" disabled={!offPw || !offCode}>Turn off</button>
		</form>
	{:else if secret}
		<p>
			Add this key to an authenticator app (Aegis, Google Authenticator, 1Password…). On the
			phone, the link below may open the app directly.
		</p>
		<div class="code-box">{grouped}</div>
		<p><a href={uri}>Open in authenticator app</a></p>
		<form class="stack" onsubmit={confirmTotp}>
			<label>
				Type the 6-digit code the app shows
				<input bind:value={code} inputmode="numeric" autocomplete="one-time-code" maxlength="6" />
			</label>
			<button class="primary" type="submit" disabled={code.length < 6}>Turn on</button>
		</form>
	{:else}
		<p class="muted">
			Off. You log in with your password only. If you turn it on, a login also needs a code from
			an app on your phone. It is optional: turn it on only if you want the extra safety.
		</p>
		<button onclick={begin}>Set up two-step login</button>
	{/if}
	{#if tErr}<div class="error" role="alert">{tErr}</div>{/if}
</section>
