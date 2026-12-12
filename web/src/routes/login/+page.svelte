<script lang="ts">
	import { goto } from '$app/navigation';
	import { api, ApiError, message, setCsrf } from '#lib/api.ts';
	import { refresh } from '#lib/session.svelte.ts';
	import Opening from '#lib/Opening.svelte';
	import DemoTour from '#lib/DemoTour.svelte';
	import { buzz } from '#lib/haptics.ts';

	let username = $state('');
	let password = $state('');
	let totp = $state('');
	let needTotp = $state(false);
	let error = $state('');
	let busy = $state(false);
	let demo = $state<{ username: string; password: string } | null>(null);
	$effect(() => {
		api('/auth/demo', { quiet: true })
			.then((r) => (demo = r.enabled ? r : null))
			.catch(() => {});
	});
	let after = '/';
	function tryDemo(path = '/') {
		after = path;
		if (!demo) return;
		username = demo.username;
		password = demo.password;
		needTotp = false;
		login(new SubmitEvent('submit'));
	}

	async function login(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			const r = await api('/auth/login', {
				body: { username, password, totp: needTotp ? totp : null },
				quiet: true
			});
			setCsrf(r.csrf);
			await refresh();
			buzz('success');
			goto(after);
			after = '/';
		} catch (err) {
			if (err instanceof ApiError && err.code === 'totp_required') {
				needTotp = true;
				error = '';
			} else {
				buzz('warn');
				error = message(err);
				totp = '';
			}
		} finally {
			busy = false;
		}
	}
</script>

{#if busy}<Opening />{/if}

<div class="card stack narrow">
	<h1>Log in</h1>
	<form class="stack" onsubmit={login}>
		<label>
			Username
			<input bind:value={username} autocomplete="username" autocapitalize="none" spellcheck="false" />
		</label>
		<label>
			Password
			<input type="password" bind:value={password} autocomplete="current-password" />
		</label>
		{#if needTotp}
			<label>
				Code from your authenticator app (or a backup code)
				<!-- svelte-ignore a11y_autofocus -->
				<input bind:value={totp} autocomplete="one-time-code" inputmode="text" autofocus />
			</label>
		{/if}
		{#if error}<div class="error" role="alert">{error}</div>{/if}
		<button class="primary" type="submit" disabled={busy || !username || !password}>
			{busy ? 'Checking…' : 'Log in'}
		</button>
	</form>
	{#if demo}
		<button class="demo" type="button" onclick={() => tryDemo()} disabled={busy}>Try the demo</button>
		<p class="muted small">Made-up money only. It resets when the server restarts.</p>
	{/if}
	{#if demo}<DemoTour {busy} ontry={tryDemo} />{/if}
	<p class="muted">
		New here? <a href="/signup">Sign up with an invite</a>.<br />
		Forgot your password? <a href="/recover">Use your recovery code</a>.
	</p>
</div>

<style>
	.demo {
		min-height: 48px;
		background: none;
		border: 1px solid var(--accent);
		color: var(--accent-ink);
		border-radius: 999px;
		font-weight: 650;
	}
	.narrow {
		max-width: 420px;
		margin: var(--s-8) auto 0;
	}
</style>
