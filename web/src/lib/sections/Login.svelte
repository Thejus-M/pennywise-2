<script lang="ts">
	import { api } from '#lib/api.ts';
	import { replay } from '#lib/motion.ts';
	import { demoAvailable, demoLogin } from '#lib/p2/bridge.ts';
	import { onMount } from 'svelte';
	let formEl = $state<HTMLFormElement>();
	let { onlogin }: { onlogin: () => void } = $props();
	let username = $state('');
	let password = $state('');
	let demo = $state(false);
	onMount(async () => (demo = await demoAvailable()));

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
			await api.post('/login', { username, password });
			onlogin();
		} catch (err) {
			error = (err as Error).message;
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
		<label>
			<span class="label">Username</span>
			<!-- svelte-ignore a11y_autofocus -->
			<input bind:value={username} autocomplete="username" autocapitalize="none" spellcheck="false" autofocus required />
		</label>
		<label>
			<span class="label">Password</span>
			<input type="password" bind:value={password} autocomplete="current-password" required />
		</label>
		{#if error}<p class="cap debit" role="alert">{error}</p>{/if}
		<button class="btn" disabled={busy || !password || !username}>{busy ? 'Checking…' : 'Log in'}</button>
		{#if demo}<button type="button" class="btn ghost" disabled={busy} onclick={tryDemo}>Try the demo</button>{/if}
		<p class="cap dim3">The same account as Pennywise 2. The demo has made-up data only.</p>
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
</style>
