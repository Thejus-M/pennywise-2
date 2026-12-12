<script lang="ts">
	import { goto } from '$app/navigation';
	import { api, message } from '#lib/api.ts';
	import RecoveryCode from '#lib/RecoveryCode.svelte';

	let invite = $state(typeof location !== 'undefined' ? location.hash.slice(1) : '');
	let pasted = $state('');
	let pasteError = $state('');

	// Accept the full invite link or just the 64-character code.
	function useInvite(e: SubmitEvent) {
		e.preventDefault();
		const m = pasted.trim().match(/([0-9a-f]{64})\s*$/i);
		if (m) {
			invite = m[1].toLowerCase();
			pasteError = '';
		} else {
			pasteError = 'That is not an invite link. Ask your admin for a new one.';
		}
	}
	let username = $state('');
	let password = $state('');
	let password2 = $state('');
	let error = $state('');
	let busy = $state(false);
	let code = $state('');

	async function signup(e: SubmitEvent) {
		e.preventDefault();
		error = '';
		if (password !== password2) {
			error = 'The two passwords are not the same.';
			return;
		}
		busy = true;
		try {
			const r = await api('/auth/signup', { body: { invite, username, password }, quiet: true });
			code = r.recovery;
			password = password2 = '';
		} catch (err) {
			error = message(err);
		} finally {
			busy = false;
		}
	}
</script>

<div class="card stack narrow">
	{#if code}
		<RecoveryCode {code} done={() => goto('/login')} />
	{:else if !invite}
		<h1>Sign up</h1>
		<p class="muted">
			Pennywise is invite-only. Open the invite link your admin sent you, or paste it here.
		</p>
		<form class="stack" onsubmit={useInvite}>
			<label>
				Invite link or code
				<input bind:value={pasted} autocomplete="off" autocapitalize="none" spellcheck="false" />
			</label>
			{#if pasteError}<div class="error" role="alert">{pasteError}</div>{/if}
			<button class="primary" type="submit" disabled={!pasted.trim()}>Continue</button>
		</form>
		<p class="muted"><a href="/login">Back to log in</a></p>
	{:else}
		<h1>Create your account</h1>
		<p class="muted">Your data is encrypted with your password. Nobody else can read it.</p>
		<form class="stack" onsubmit={signup}>
			<label>
				Username (3–32: a-z 0-9 . _ -)
				<input bind:value={username} autocomplete="username" autocapitalize="none" spellcheck="false" />
			</label>
			<label>
				Password (12 or more characters)
				<input type="password" bind:value={password} autocomplete="new-password" />
			</label>
			<label>
				Password again
				<input type="password" bind:value={password2} autocomplete="new-password" />
			</label>
			{#if error}<div class="error" role="alert">{error}</div>{/if}
			<button class="primary" type="submit" disabled={busy || !username || !password}>
				{busy ? 'Creating…' : 'Create account'}
			</button>
		</form>
		<p class="muted">Already have an account? <a href="/login">Log in</a></p>
	{/if}
</div>

<style>
	.narrow {
		max-width: 460px;
		margin: var(--s-8) auto 0;
	}
</style>
