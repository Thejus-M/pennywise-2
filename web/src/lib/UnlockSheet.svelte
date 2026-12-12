<script lang="ts">
	import { api, message } from './api.ts';
	import { app } from './session.svelte.ts';
	import Opening from './Opening.svelte';
	import { buzz } from './haptics.ts';
	import { device, unlockWith } from './passcode.ts';

	let { onunlocked }: { onunlocked: () => void } = $props();
	let password = $state('');
	let code = $state('');
	let error = $state('');
	let busy = $state(false);
	// A passcode on this browser: the 6-digit pad first, the password one tap away.
	let usePasscode = $state(!!device(app.user?.username));
	let codeEl = $state<HTMLInputElement>();

	function done() {
		password = '';
		code = '';
		buzz('success');
		app.locked = false;
		onunlocked();
	}

	async function unlock(e: SubmitEvent) {
		e.preventDefault();
		busy = true;
		error = '';
		try {
			await api('/auth/unlock', { body: { password } });
			done();
		} catch (err) {
			buzz('warn');
			error = message(err);
		} finally {
			busy = false;
		}
	}

	async function tryCode() {
		if (code.length !== 6 || busy) return;
		busy = true;
		error = '';
		try {
			if (await unlockWith(app.user?.username ?? '', code)) done();
			else {
				usePasscode = false;
				error = 'Too many wrong passcodes. The passcode is off on this device; type your password.';
				buzz('warn');
			}
		} catch {
			code = '';
			if (codeEl) codeEl.value = '';
			buzz('warn');
			error = 'Wrong passcode. After 5 wrong ones, the password is needed.';
		} finally {
			busy = false;
			setTimeout(() => codeEl?.focus(), 0);
		}
	}

	function typed(e: Event) {
		code = (e.target as HTMLInputElement).value.replace(/\D/g, '').slice(0, 6);
		(e.target as HTMLInputElement).value = code;
		if (code.length === 6) tryCode();
	}
</script>

{#if busy}<Opening />{/if}

<div class="scrim">
	{#if usePasscode}
		<div class="sheet card stack" role="dialog" aria-labelledby="unlock-title">
			<h2 id="unlock-title">Your vault is locked</h2>
			<p class="muted">Type your passcode.</p>
			<label class="pad">
				<span class="sr">Passcode</span>
				<!-- svelte-ignore a11y_autofocus -->
				<input
					class="code-input"
					type="password"
					inputmode="numeric"
					autocomplete="one-time-code"
					maxlength="6"
					autofocus
					bind:this={codeEl}
					oninput={typed}
					readonly={busy}
				/>
				<span class="dots" aria-hidden="true">
					{#each [0, 1, 2, 3, 4, 5] as i (i)}<span class="d" class:on={i < code.length}></span>{/each}
				</span>
			</label>
			{#if error}<div class="error" role="alert">{error}</div>{/if}
			<button class="link" type="button" onclick={() => ((usePasscode = false), (error = ''))}>Use the password</button>
		</div>
	{:else}
		<form class="sheet card stack" onsubmit={unlock} aria-labelledby="unlock-title">
			<h2 id="unlock-title">Your vault is locked</h2>
			<p class="muted">
				It locks after a while without use, and when the server restarts. Type your password to
				open it. You stay logged in.
			</p>
			<label>
				Password
				<!-- svelte-ignore a11y_autofocus -->
				<input type="password" bind:value={password} autocomplete="current-password" autofocus />
			</label>
			{#if error}<div class="error" role="alert">{error}</div>{/if}
			<button class="primary" type="submit" disabled={busy || !password}>
				{busy ? 'Unlocking…' : 'Unlock'}
			</button>
			{#if device(app.user?.username)}
				<button class="link" type="button" onclick={() => ((usePasscode = true), (error = ''))}>Use the passcode</button>
			{/if}
		</form>
	{/if}
</div>

<style>
	.scrim {
		position: fixed;
		inset: 0;
		background: var(--scrim);
		display: grid;
		place-items: end center;
		padding: var(--s-4);
		z-index: 10;
	}
	.sheet {
		width: min(440px, 100%);
		box-shadow: var(--elev);
		margin: 0;
	}
	.pad {
		position: relative;
		display: grid;
		place-items: center;
		padding: var(--s-3) 0;
		cursor: text;
	}
	.code-input {
		position: absolute;
		inset: 0;
		opacity: 0;
		width: 100%;
		height: 100%;
		font-size: 16px;
	}
	.dots {
		display: flex;
		gap: 14px;
	}
	.d {
		width: 16px;
		height: 16px;
		border-radius: 50%;
		border: 2px solid var(--line-strong, var(--line));
		transition: background 0.12s, transform 0.12s;
	}
	.d.on {
		background: var(--accent);
		border-color: var(--accent);
		transform: scale(1.1);
	}
	.pad:focus-within .dots {
		outline: 2px solid rgb(var(--accent-rgb) / 0.5);
		outline-offset: 10px;
		border-radius: 12px;
	}
	.sr {
		position: absolute;
		width: 1px;
		height: 1px;
		overflow: hidden;
		clip: rect(0 0 0 0);
	}
	@media (min-width: 700px) {
		.scrim {
			place-items: center;
		}
	}
	@media (prefers-reduced-motion: reduce) {
		.d {
			transition: none;
		}
	}
</style>
