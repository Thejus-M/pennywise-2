<script lang="ts">
	import Button from '#lib/ui/Button.svelte';
	import { api } from '#lib/api.ts';
	import { replay } from '#lib/motion.ts';
	import { demoAvailable, demoLogin, lockedUser, openedOffline, recover, unlockedHere } from '#lib/p2/bridge.ts';
	import * as device from '#lib/device.ts';
	import { noAnswer, p2 } from '#lib/p2/client.ts';
	import { onMount } from 'svelte';
	import RecoveryCode from '#lib/auth/RecoveryCode.svelte';
	import { codeFrom } from '#lib/shell/ask.ts';
	import * as finger from '#lib/auth/fingerprint.ts';
	import * as autolock from '#lib/autolock.ts';
	let formEl = $state<HTMLFormElement>();
	let { onlogin, note = '' }: { onlogin: (offline?: boolean) => void; note?: string } = $props();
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
	let renewed = $state(false);
	onMount(async () => {
		if (location.pathname === '/signup' && location.hash.length > 1) {
			invite = location.hash.slice(1);
			mode = 'signup';
		}
		if (mode === 'login' && finger.saved()) {
			await lookForFinger();
		}
		demo = await demoAvailable();
	});
	/** Only for a session that is logged in: the finger opens the vault, not the account. */
	let looking = false;
	async function lookForFinger() {
		// The network, the page in sight and the timer can all ask at once.
		if (looking) return;
		looking = true;
		try {
			await look();
		} finally {
			looking = false;
		}
	}
	async function look() {
		// A lock that did not reach the server goes first, else its session is still open.
		if (autolock.mustLock()) await autolock.lockNow();
		// A tap can open the saved data, also before the server's silence is sure.
		const slow = setTimeout(() => (alone = finger.offlineUser()), navigator.onLine === false ? 0 : 2000);
		const user = await lockedUser();
		clearTimeout(slow);
		// No answer (a phone that wakes before its network): look again when it is back.
		unsure = user === null;
		alone = unsure ? finger.offlineUser() : '';
		if (user && finger.saved(user)) {
			fingerLater = false;
			locked = username = user;
			// A tap can be asking already.
			if (!busy) void byFinger(true);
		} else fingerLater = !unsure && !!finger.saved();
	}
	let unsure = $state(false);
	/** The server does not answer: the finger can open what is saved on this device for this user. */
	let alone = $state('');
	function again() {
		if (unsure && !busy && !document.hidden && mode === 'login') void lookForFinger();
	}
	onMount(() => {
		const t = setInterval(again, 4000);
		window.addEventListener('online', again);
		document.addEventListener('visibilitychange', again);
		// Another window logged out: the finger no longer opens anything here.
		const elsewhere = () => {
			if (finger.isOut() && (locked || alone)) [locked, alone, fingerLater] = ['', '', !!finger.saved()];
		};
		window.addEventListener('storage', elsewhere);
		return () => {
			window.removeEventListener('storage', elsewhere);
			clearInterval(t);
			window.removeEventListener('online', again);
			document.removeEventListener('visibilitychange', again);
		};
	});
	let locked = $state('');
	let fingerLater = $state(false);
	/** `auto`: asked when the page opened. Some browsers want a tap first; then the button is there. */
	async function byFinger(auto = false) {
		busy = true;
		error = '';
		try {
			const r = locked ? await finger.unlock(locked) : await finger.unlock(alone, () => lockedUser(3000));
			if (r === 'offline') {
				openedOffline();
				return onlogin(true);
			}
			if (r === 'nothing') error = 'Pennywise does not answer, and the fingerprint cannot open the data saved on this device. Type your password.';
			if (r === 'out') {
				locked = alone = '';
				fingerLater = true;
			}
			if (r === 'open') {
				unlockedHere();
				return await signedIn('');
			}
			if (r === 'stopped' && !auto) error = 'The finger check stopped or took too long. Try again, or type your password.';
			if (r === 'gone') {
				locked = alone = '';
				error = 'The fingerprint does not work here any more. Log in with your password, then turn it on again in Settings, Security.';
			}
		} catch (err) {
			// A browser that wants a tap first is no error. A server that refuses is one.
			if (!auto || (err as { status?: number }).status) error = (err as Error).message;
		} finally {
			busy = false;
		}
	}

	/** Open the data saved on this device for the user the server just accepted. */
	async function signedIn(pw: string) {
		const s = await api.get<{ username: string }>('/session').catch(() => null);
		// The server took this name with the password: it counts also when the next answer does not come.
		const user = s?.username || (pw ? username.trim().toLowerCase() : '');
		if (user) finger.loggedIn(user);
		if (user) await (pw ? device.enter(user, pw) : device.claim(user));
		if (pw && user && (await finger.offerTo(user))) {
			offer = { user, pw };
			return;
		}
		onlogin();
	}
	/** Logged in with the password on a device that has a finger, face or screen lock. */
	let offer = $state<{ user: string; pw: string } | null>(null);
	async function useFinger() {
		busy = true;
		error = '';
		try {
			if (!(await finger.turnOn(offer!.user, offer!.pw))) return void (error = 'The finger check stopped or took too long. Try again, or go on without it.');
			offer = null;
			onlogin();
		} catch (err) {
			error = (err as Error).message;
		} finally {
			busy = false;
		}
	}
	// Logged in, and the question still open: put away now, the app locks as at any other place.
	function hidden() {
		if (!document.hidden || !offer || busy || autolock.choice().after < 0) return;
		offer = null;
		void autolock.lockNow().then(() => device.lock()).then(() => location.reload());
	}
	function noFinger() {
		finger.notNow(offer!.user);
		offer = null;
		onlogin();
	}
	async function tryDemo() {
		busy = true;
		error = '';
		try {
			if (await demoLogin()) await signedIn('');
		} catch (err) {
			error = (err as Error).message;
		} finally {
			busy = false;
		}
	}
	let error = $state('');
	let busy = $state(false);

	/** Another form: no password stays in a box that means something else. */
	function go(to: 'login' | 'signup' | 'recover') {
		mode = to;
		password = password2 = code = totp = error = '';
		needCode = false;
	}
	/** The recovery code is kept. After a sign-up, log in with the password that was just made. */
	async function kept() {
		recovery = '';
		try {
			if (!renewed) await api.post('/login', { username, password });
			await signedIn(password);
		} catch (err) {
			go('login');
			error = (err as Error).message;
		}
	}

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
				renewed = false;
				history.replaceState(null, '', '/');
				return;
			}
			if (mode === 'recover') {
				const r = await recover({ username, code, new_password: password, ...(totp ? { totp } : {}) });
				recovery = r.recovery;
				renewed = true;
				return;
			}
			await api.post('/login', { username, password, ...(totp ? { totp } : {}) });
			await signedIn(password);
		} catch (err) {
			if (mode === 'login' && noAnswer((err as { status?: number }).status)) {
				// The server does not answer: the data saved on this device opens with the same password.
				const r = await device.enterOffline(username, password);
				if (r === 'open') {
					openedOffline();
					finger.loggedIn(device.who());
					return onlogin(true);
				}
				error = `Pennywise does not answer at ${location.host}. ${r === 'wrong' ? 'The password does not open the data saved on this device.' : 'No data of this user is saved on this device.'}`;
				return replay(formEl, 'shake');
			}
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

<svelte:document onvisibilitychange={hidden} />

<main>
	<div class="brand">
		<img src="/icon.svg" alt="" width="48" height="48" />
		<h1>pennywise</h1>
	</div>
	{#if recovery}
		<div class="col enter"><RecoveryCode code={recovery} {username} {renewed} ondone={kept} /></div>
	{:else if offer}
		<div class="col enter">
			<p class="ask">Use your fingerprint next time?</p>
			<p class="cap dim2">When Pennywise locks, your finger, face or screen lock opens it again. After a log out, the password is needed once.</p>
			{#if error}<p class="cap debit" role="alert">{error}</p>{/if}
			<Button kind="main" icon="finger" {busy} onclick={useFinger}>Use my fingerprint</Button>
			<Button kind="quiet" disabled={busy} onclick={noFinger}>Not now</Button>
		</div>
	{:else}
	<form onsubmit={submit} bind:this={formEl} class="col enter">

			{#if note && mode === 'login'}<p class="cap dim2" role="status">{note}</p>{/if}
			{#if locked && mode === 'login'}
				<Button kind="main" icon="finger" {busy} onclick={() => byFinger()}>Unlock with your fingerprint</Button>
				<p class="cap dim2 or">or type the password of {locked}</p>
			{:else if alone && mode === 'login'}
				<Button kind="main" icon="finger" {busy} onclick={() => byFinger()}>Open with your fingerprint</Button>
				<p class="cap dim2 or">Pennywise does not answer. This opens the data saved on this device. Or type your password.</p>
			{:else if fingerLater && mode === 'login'}
				<p class="cap dim2">You are logged out, so the password is needed once. After that, your fingerprint works again.</p>
			{/if}
			{#if mode === 'signup'}<p class="cap dim2">Make your account. Your payments stay in your own locked vault.</p>{/if}
			{#if mode === 'recover'}<p class="cap dim2">You need the recovery code that you got when you made the account. Without it nobody can open this vault, also not the admin.</p>{/if}
			<label>
				<span class="label">Username</span>
				<!-- svelte-ignore a11y_autofocus -->
				<input bind:value={username} autocomplete="username" autocapitalize="none" spellcheck="false" autofocus={!finger.saved()} required />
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
			{#if needCode}
				<label>
					<span class="label">Code from your authenticator app</span>
					<input bind:value={totp} inputmode="numeric" autocomplete="one-time-code" onpaste={(e) => { e.preventDefault(); totp = codeFrom(e.clipboardData?.getData('text') ?? '', 6); }} />
				</label>
			{/if}
			{#if error}<p class="cap debit" role="alert">{error}</p>{/if}
			<Button type="submit" kind={locked && mode === 'login' ? 'tonal' : 'main'} disabled={busy || !password || !username}>
				{busy ? 'Checking…' : mode === 'signup' ? 'Make account' : mode === 'recover' ? 'Set new password' : 'Log in'}
			</Button>
			{#if mode === 'login'}
				{#if demo}<Button kind="quiet" disabled={busy} onclick={tryDemo}>Try the demo</Button>{/if}
				<button type="button" class="link cap dim2" onclick={() => go('recover')}>Forgot the password?</button>
			{:else}
				<button type="button" class="link cap dim2" onclick={() => go('login')}>Back to log in</button>
			{/if}
	</form>
	{/if}
</main>

<style>
	main { min-height: 100dvh; display: grid; align-content: center; justify-items: center; gap: 16px; padding: 24px 16px; }
	.brand { display: flex; align-items: center; gap: 12px; width: min(100%, 360px); }
	h1 { margin: 0; font-size: 22px; }
	.col { width: min(100%, 360px); display: grid; gap: 14px; }
	label { display: grid; gap: 6px; }
	.label { font-size: 13px; font-weight: 600; color: var(--dim-1); }
	/* 16 px: a phone does not zoom into the field. */
	input { height: 46px; padding: 0 14px; border-radius: var(--r-md); background: var(--surface); border: 1px solid var(--border-normal); color: var(--fg); font-size: 16px; }
	input:focus { outline: 2px solid var(--focus); border-color: transparent; }
	p { margin: 0; line-height: 1.45; }
	.cap { font-size: 13px; }
	.ask { margin: 0; font-size: 18px; font-weight: 700; }
	.or { text-align: center; }
	.link { min-height: 44px; padding: 0 12px; background: none; border: 0; justify-self: center; text-decoration: underline; }
</style>
