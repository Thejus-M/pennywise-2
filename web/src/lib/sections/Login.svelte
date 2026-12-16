<script lang="ts">
	import { api } from '#lib/api.ts';
	import { replay } from '#lib/motion.ts';
	import { demoAvailable, demoLogin } from '#lib/p2/bridge.ts';
	import { p2, setCsrf } from '#lib/p2/client.ts';
	import { invalidate } from '#lib/p2/bridge.ts';
	import { onMount } from 'svelte';
	let formEl = $state<HTMLFormElement>();
	let { onlogin }: { onlogin: () => void } = $props();
	let username = $state('');
	let password = $state('');
	let demo = $state(false);
	// Login, sign-up with an invite link (/signup#token) or a new password with the recovery code.
	let mode = $state<'login' | 'signup' | 'recover'>('login');
	let invite = '';
	let totp = $state('');
	let needCode = $state(false);
	let code = $state('');
	let password2 = $state('');
	let recovery = $state('');
	let signedIn = false;
	onMount(async () => {
		if (location.pathname === '/signup' && location.hash.length > 1) {
			invite = location.hash.slice(1);
			mode = 'signup';
		}
		demo = await demoAvailable();
	});

	async function tryDemo() {
		busy = true;
		error = '';
		try {
			if (await demoLogin()) onlogin();
		} catch (err) {
			error = (err as Error).message;
		} finally {
			busy = false;
		}
	}
	let error = $state('');
	let busy = $state(false);

	async function submit(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			if (mode !== 'login' && password.length < 12) throw new Error('The password needs 12 characters or more.');
			if (mode !== 'login' && password !== password2) throw new Error('The two passwords are not the same.');
			if (mode === 'signup') {
				const r = await p2('/auth/signup', { body: { invite, username, password } });
				recovery = r.recovery;
				history.replaceState(null, '', '/');
				mode = 'login';
				return;
			}
			if (mode === 'recover') {
				const r = await p2('/auth/recover', { body: { username, code, new_password: password, ...(totp ? { totp } : {}) } });
				setCsrf(r.csrf);
				invalidate();
				recovery = r.recovery;
				signedIn = true;
				mode = 'login';
				return;
			}
			await api.post('/login', { username, password, ...(totp ? { totp } : {}) });
			onlogin();
		} catch (err) {
			error = (err as Error).message;
			if (/authenticator/.test(error)) {
				needCode = true;
				error = '';
			}
			replay(formEl, 'shake');
		} finally {
			busy = false;
		}
	}
</script>

<main>
	<form onsubmit={submit} bind:this={formEl} class="enter">
		<img src="/icon.svg" alt="" width="48" height="48" />
		<h1>pennywise</h1>
		{#if recovery}
			<p class="cap">Your recovery code. Write it down and keep it safe: it is the only way back in if you forget the password.</p>
			<pre class="code">{recovery}</pre>
			<button type="button" class="btn" onclick={() => ((recovery = ''), signedIn && onlogin())}>I wrote it down</button>
		{:else}
			{#if mode === 'signup'}<p class="cap dim2">Make your account. Your payments stay in your own locked vault.</p>{/if}
			{#if mode === 'recover'}<p class="cap dim2">Set a new password with your recovery code.</p>{/if}
			<label>
				<span class="label">Username</span>
				<!-- svelte-ignore a11y_autofocus -->
				<input bind:value={username} autocomplete="username" autocapitalize="none" spellcheck="false" autofocus required />
			</label>
			{#if mode === 'recover'}
				<label>
					<span class="label">Recovery code</span>
					<input bind:value={code} autocapitalize="characters" spellcheck="false" required />
				</label>
			{/if}
			<label>
				<span class="label">{mode === 'login' ? 'Password' : 'New password'}</span>
				<input type="password" bind:value={password} autocomplete={mode === 'login' ? 'current-password' : 'new-password'} required />
			</label>
			{#if mode !== 'login'}
				<label>
					<span class="label">New password again</span>
					<input type="password" bind:value={password2} autocomplete="new-password" required />
				</label>
			{/if}
			{#if needCode || mode === 'recover'}
				<label>
					<span class="label">Code from your authenticator app{mode === 'recover' ? ' (if on)' : ''}</span>
					<input bind:value={totp} inputmode="numeric" autocomplete="one-time-code" />
				</label>
			{/if}
			{#if error}<p class="cap debit" role="alert">{error}</p>{/if}
			<button class="btn" disabled={busy || !password || !username}>
				{busy ? 'Checking…' : mode === 'signup' ? 'Make account' : mode === 'recover' ? 'Set new password' : 'Log in'}
			</button>
			{#if mode === 'login'}
				{#if demo}<button type="button" class="btn ghost" disabled={busy} onclick={tryDemo}>Try the demo</button>{/if}
				<button type="button" class="link cap dim2" onclick={() => ((mode = 'recover'), (error = ''))}>Forgot the password?</button>
			{:else}
				<button type="button" class="link cap dim2" onclick={() => ((mode = 'login'), (error = ''))}>Back to log in</button>
			{/if}
		{/if}
	</form>
</main>

<style>
	main {
		min-height: 100dvh;
		display: grid;
		place-items: center;
		padding: 16px;
	}
	form {
		width: min(100%, calc(260 * var(--dp)));
		display: grid;
		gap: calc(10 * var(--dp));
	}
	h1 {
		margin: 0 0 calc(6 * var(--dp));
		font-size: var(--fs-title);
	}
	label {
		display: grid;
		gap: calc(4 * var(--dp));
	}
	.label {
		font-size: var(--fs-caption);
		font-weight: 700;
		color: var(--dim-2);
	}
	input {
		height: calc(30 * var(--dp));
		padding: 0 calc(10 * var(--dp));
		border-radius: calc(8 * var(--dp));
		background: var(--chip);
		border: 1px solid transparent;
	}
	input:focus {
		border-color: var(--accent);
	}
	.btn {
		height: calc(28 * var(--dp));
		border-radius: var(--radius);
		color: var(--accent);
		font-weight: 700;
		background: rgb(var(--accent-rgb) / 0.06);
		border: 1px solid rgb(var(--accent-rgb) / 0.4);
	}
	.btn.ghost {
		color: var(--dim-2);
		background: none;
		border-color: var(--chip);
	}
	.btn:disabled {
		opacity: 0.5;
	}
	p {
		margin: 0;
	}
	.link {
		background: none;
		border: 0;
		justify-self: center;
		text-decoration: underline;
	}
	.code {
		margin: 0;
		padding: 10px;
		border-radius: var(--radius);
		background: var(--chip);
		font-family: ui-monospace, monospace;
		white-space: pre-wrap;
		word-break: break-all;
	}
</style>
