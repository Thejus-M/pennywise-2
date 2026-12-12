<script lang="ts">
	import { goto } from '$app/navigation';
	import { api, ApiError, message, setCsrf } from '#lib/api.ts';
	import { refresh } from '#lib/session.svelte.ts';
	import RecoveryCode from '#lib/RecoveryCode.svelte';

	let username = $state('');
	let code = $state('');
	let password = $state('');
	let password2 = $state('');
	let totp = $state('');
	let needTotp = $state(false);
	let error = $state('');
	let busy = $state(false);
	let newCode = $state('');

	async function recover(e: SubmitEvent) {
		e.preventDefault();
		error = '';
		if (password !== password2) {
			error = 'The two passwords are not the same.';
			return;
		}
		busy = true;
		try {
			const r = await api('/auth/recover', {
				body: { username, code, new_password: password, totp: needTotp ? totp : null },
				quiet: true
			});
			setCsrf(r.csrf);
			newCode = r.recovery;
			code = password = password2 = '';
		} catch (err) {
			if (err instanceof ApiError && err.code === 'totp_required') needTotp = true;
			else error = message(err);
		} finally {
			busy = false;
		}
	}

	async function finished() {
		await refresh();
		goto('/');
	}
</script>

<div class="card stack narrow">
	{#if newCode}
		<div class="ok">Your password is changed. Your old recovery code no longer works.</div>
		<RecoveryCode code={newCode} done={finished} />
	{:else}
		<h1>Recover your account</h1>
		<p class="muted">
			Use the recovery code you saved at signup. You set a new password and get a new recovery
			code.
		</p>
		<form class="stack" onsubmit={recover}>
			<label>
				Username
				<input bind:value={username} autocomplete="username" autocapitalize="none" spellcheck="false" />
			</label>
			<label>
				Recovery code
				<input bind:value={code} autocomplete="off" autocapitalize="characters" spellcheck="false" />
			</label>
			<label>
				New password (12 or more characters)
				<input type="password" bind:value={password} autocomplete="new-password" />
			</label>
			<label>
				New password again
				<input type="password" bind:value={password2} autocomplete="new-password" />
			</label>
			{#if needTotp}
				<label>
					Code from your authenticator app (or a backup code)
					<input bind:value={totp} autocomplete="one-time-code" />
				</label>
			{/if}
			{#if error}<div class="error" role="alert">{error}</div>{/if}
			<button class="primary" type="submit" disabled={busy || !username || !code || !password}>
				{busy ? 'Checking…' : 'Recover'}
			</button>
		</form>
		<p class="muted"><a href="/login">Back to log in</a></p>
	{/if}
</div>

<style>
	.narrow {
		max-width: 460px;
		margin: var(--s-8) auto 0;
	}
</style>
