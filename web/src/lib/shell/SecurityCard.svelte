<script lang="ts">
	// Settings → Security: password, two-step codes (TOTP) and, for an admin,
	// the people on this server (invites, turn off, erase data). Talks to the
	// Pennywise 2 auth and admin routes directly (no Pennywise 1 path exists).
	import { onMount } from 'svelte';
	import { p2, setCsrf } from '#lib/p2/client.ts';
	import { store } from '#lib/store.svelte.ts';
	import * as device from '#lib/device.ts';

	let { i = 3 }: { i?: number } = $props();

	let me = $state<{ username: string; role: string; totp: boolean } | null>(null);
	const fail = (e: unknown) => store.toast((e as Error).message, 'debit');

	async function loadMe() {
		me = await p2('/auth/session').catch(() => null);
		if (me?.role === 'admin') loadUsers();
	}
	onMount(loadMe);

	// ---- password ----
	let pwOpen = $state(false);
	let oldPw = $state('');
	let newPw = $state('');
	let newPw2 = $state('');
	async function changePassword() {
		if (newPw.length < 12) return store.toast('The new password needs 12 characters or more.', 'debit');
		if (newPw !== newPw2) return store.toast('The two new passwords are not the same.', 'debit');
		try {
			await p2('/auth/password', { body: { old: oldPw, new: newPw } });
			const s = await p2('/auth/session');
			setCsrf(s.csrf);
			await device.changePassword(s.username, oldPw, newPw);
			oldPw = newPw = newPw2 = '';
			pwOpen = false;
			store.toast('Password changed. Other devices are signed out.', 'credit');
		} catch (e) {
			fail(e);
		}
	}

	// ---- two-step codes ----
	let setup = $state<{ secret: string; uri: string } | null>(null);
	let code = $state('');
	let backup = $state<string[] | null>(null);
	let offOpen = $state(false);
	let offPw = $state('');
	async function totpBegin() {
		try {
			setup = await p2('/auth/totp/begin', { body: {} });
		} catch (e) {
			fail(e);
		}
	}
	async function totpConfirm() {
		try {
			const r = await p2('/auth/totp/confirm', { body: { code: code.trim() } });
			backup = r.backup_codes;
			setup = null;
			code = '';
			await loadMe();
		} catch (e) {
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

	// ---- admin ----
	let users = $state<any[]>([]);
	let invite = $state('');
	let inviteAdmin = $state(false);
	let clearing = $state<string | null>(null);
	let clearTyped = $state('');
	async function loadUsers() {
		users = (await p2('/admin/users').catch(() => ({ users: [] }))).users;
	}
	async function makeInvite() {
		try {
			const r = await p2('/admin/invites', { body: inviteAdmin ? { role: 'admin' } : {} });
			invite = location.origin + r.path;
		} catch (e) {
			fail(e);
		}
	}
	async function setActive(u: string, on: boolean) {
		try {
			await p2(`/admin/users/${encodeURIComponent(u)}/${on ? 'enable' : 'disable'}`, { body: {} });
			await loadUsers();
		} catch (e) {
			fail(e);
		}
	}
	async function clearUser(u: string) {
		try {
			await p2(`/admin/users/${encodeURIComponent(u)}/clear`, { body: { confirm: clearTyped } });
			clearing = null;
			clearTyped = '';
			store.toast(`All of ${u}'s data is erased.`, 'credit');
		} catch (e) {
			fail(e);
		}
	}
	const when = (t: string | null) => (t ? new Date(t).toLocaleDateString() : 'never');
</script>

<section class="card stagger-in" style="--i: {i}">
	<h2>Security</h2>
	{#if me}<p class="cap dim1">Signed in as <b>{me.username}</b>{me.role === 'admin' ? ' (admin)' : ''}.</p>{/if}

	<div class="line">
		<span class="k">Password</span>
		<button class="btn quiet" onclick={() => (pwOpen = !pwOpen)}>{pwOpen ? 'Cancel' : 'Change'}</button>
	</div>
	{#if pwOpen}
		<form class="stack" onsubmit={(e) => (e.preventDefault(), changePassword())}>
			<input type="password" autocomplete="current-password" placeholder="Current password" bind:value={oldPw} />
			<input type="password" autocomplete="new-password" placeholder="New password (12+ characters)" bind:value={newPw} />
			<input type="password" autocomplete="new-password" placeholder="New password again" bind:value={newPw2} />
			<button class="btn" type="submit">Change password</button>
			<p class="cap dim3">Every other device signs out. Your recovery code still works.</p>
		</form>
	{/if}

	<div class="line">
		<span class="k">Two-step codes</span>
		{#if me?.totp}
			<button class="btn quiet" onclick={() => (offOpen = !offOpen)}>{offOpen ? 'Cancel' : 'Turn off'}</button>
		{:else if !setup}
			<button class="btn quiet" onclick={totpBegin}>Turn on</button>
		{/if}
	</div>
	{#if setup}
		<div class="stack">
			<p class="cap dim1">Add this key in an authenticator app (Aegis, Google Authenticator, 1Password), then type the 6-digit code it shows.</p>
			<input class="mono" readonly value={setup.secret} onfocus={(e) => (e.currentTarget as HTMLInputElement).select()} aria-label="Secret key" />
			<a class="btn ghost" href={setup.uri}>Open in authenticator app</a>
			<input inputmode="numeric" maxlength="6" placeholder="6-digit code" bind:value={code} />
			<button class="btn" onclick={totpConfirm}>Confirm</button>
		</div>
	{/if}
	{#if backup}
		<div class="stack">
			<p class="cap">Two-step codes are on. Keep these backup codes somewhere safe. Each one works once, and you see them only now.</p>
			<pre class="mono codes">{backup.join('\n')}</pre>
			<button class="btn quiet" onclick={() => (backup = null)}>I saved them</button>
		</div>
	{/if}
	{#if offOpen}
		<form class="stack" onsubmit={(e) => (e.preventDefault(), totpOff())}>
			<input type="password" autocomplete="current-password" placeholder="Password" bind:value={offPw} />
			<input inputmode="numeric" placeholder="Code or backup code" bind:value={code} />
			<button class="btn" type="submit">Turn off two-step codes</button>
		</form>
	{/if}
</section>

{#if me?.role === 'admin'}
	<section class="card stagger-in" style="--i: {i + 1}">
		<h2>People on this server</h2>
		<p class="cap dim1">Each person has their own locked vault. You can turn a login off or erase its data; you never see anyone's payments.</p>
		<ul class="users">
			{#each users as u (u.username)}
				<li>
					<div>
						<b>{u.username}</b>
						<span class="cap dim2">{u.role} · {u.state} · last login {when(u.last_login_at)}{u.totp ? ' · two-step on' : ''}</span>
					</div>
					{#if u.username !== me.username}
						<div class="wrap">
							<button class="btn quiet" onclick={() => setActive(u.username, u.state !== 'active')}>{u.state === 'active' ? 'Turn off' : 'Turn on'}</button>
							<button class="btn quiet" onclick={() => ((clearing = clearing === u.username ? null : u.username), (clearTyped = ''))}>Erase data</button>
						</div>
					{/if}
					{#if clearing === u.username}
						<div class="stack">
							<p class="cap">This erases every payment, account, bank and bill of <b>{u.username}</b>. It cannot be undone. Type the username to confirm.</p>
							<input placeholder={u.username} bind:value={clearTyped} />
							<button class="btn danger" disabled={clearTyped !== u.username} onclick={() => clearUser(u.username)}>Erase all data</button>
						</div>
					{/if}
				</li>
			{/each}
		</ul>
		<div class="line">
			<span class="k">Invite someone</span>
			<label class="cap"><input type="checkbox" bind:checked={inviteAdmin} /> as admin</label>
			<button class="btn quiet" onclick={makeInvite}>Make link</button>
		</div>
		{#if invite}
			<input class="feed" readonly value={invite} onfocus={(e) => (e.currentTarget as HTMLInputElement).select()} aria-label="Invite link" />
			<p class="cap dim3">The link works once, for 72 hours.</p>
		{/if}
	</section>
{/if}

<style>
	.stack {
		display: grid;
		gap: 8px;
		margin: 8px 0 12px;
	}
	.stack input,
	.feed {
		min-height: 44px;
		width: 100%;
	}
	.mono {
		font-family: ui-monospace, monospace;
	}
	.codes {
		margin: 0;
		padding: 10px;
		border-radius: var(--radius, 10px);
		background: var(--chip-active, rgba(127, 127, 127, 0.12));
	}
	.users {
		list-style: none;
		padding: 0;
		margin: 8px 0;
		display: grid;
		gap: 10px;
	}
	.users li > div:first-child {
		display: grid;
	}
	.wrap {
		display: flex;
		gap: 8px;
		flex-wrap: wrap;
	}
	.danger {
		color: var(--debit, #c33);
	}
</style>
