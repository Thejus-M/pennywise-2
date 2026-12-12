<script lang="ts">
	import { api, message } from '#lib/api.ts';
	import { app } from '#lib/session.svelte.ts';

	type U = {
		username: string;
		role: string;
		state: string;
		created_at: string;
		last_login_at: string | null;
		totp: boolean;
	};
	let users = $state<U[]>([]);
	let error = $state('');
	let link = $state('');
	let role = $state('user');

	async function load() {
		try {
			users = (await api('/admin/users')).users;
		} catch (e) {
			error = message(e);
		}
	}
	load();

	async function invite() {
		error = '';
		try {
			const r = await api('/admin/invites', { body: { role } });
			link = location.origin + r.path;
		} catch (e) {
			error = message(e);
		}
	}

	async function setState(u: U, active: boolean) {
		error = '';
		try {
			await api(`/admin/users/${encodeURIComponent(u.username)}/${active ? 'enable' : 'disable'}`, {
				body: {}
			});
			await load();
		} catch (e) {
			error = message(e);
		}
	}

	// Clearing a user's data: the admin types the username again to confirm.
	let clearing = $state<string | null>(null);
	let confirmName = $state('');
	let cleared = $state('');
	async function clearData(u: U) {
		error = '';
		try {
			await api(`/admin/users/${encodeURIComponent(u.username)}/clear`, { body: { confirm: confirmName } });
			clearing = null;
			confirmName = '';
			if (u.username === app.user?.username) {
				location.href = '/login';
				return;
			}
			cleared = u.username;
			await load();
		} catch (e) {
			error = message(e);
		}
	}

	const day = (s: string | null) => (s ? s.slice(0, 16).replace('T', ' ') : '—');
</script>

<h1>Admin</h1>
<p class="muted">You see accounts only. Nobody, including the admin, can see what is in a vault.</p>

{#if app.user?.role !== 'admin'}
	<p>Not found.</p>
{:else}
	<section class="card stack">
		<h2>Invite someone</h2>
		<div class="row">
			<select bind:value={role} style="width:auto">
				<option value="user">User</option>
				<option value="admin">Admin</option>
			</select>
			<button class="primary" onclick={invite}>Make invite link</button>
		</div>
		{#if link}
			<p>Send this link. It works once, for 72 hours.</p>
			<div class="code-box">{link}</div>
		{/if}
	</section>

	<section class="card stack">
		<h2>Users</h2>
		<table>
			<thead>
				<tr><th>User</th><th>Role</th><th>State</th><th>2-step</th><th>Last login (UTC)</th><th></th></tr>
			</thead>
			<tbody>
				{#each users as u (u.username)}
					<tr>
						<td>{u.username}</td>
						<td>{u.role}</td>
						<td>{u.state}</td>
						<td>{u.totp ? 'on' : 'off'}</td>
						<td>{day(u.last_login_at)}</td>
						<td class="acts">
							{#if u.username !== app.user?.username}
								{#if u.state === 'active'}
									<button class="danger" onclick={() => setState(u, false)}>Disable</button>
								{:else}
									<button onclick={() => setState(u, true)}>Enable</button>
								{/if}
							{/if}
							<button class="danger" onclick={() => ((clearing = u.username), (confirmName = ''), (cleared = ''))}>Clear data</button>
						</td>
					</tr>
					{#if clearing === u.username}
						<tr>
							<td colspan="6">
								<form class="stack confirm" onsubmit={(e) => (e.preventDefault(), clearData(u))}>
									<p>
										<b>This erases all of {u.username}'s data for good:</b> payments, accounts, banks and their saved
										logins, bills, splits and settings. Their login and password stay, and the next login starts
										empty. {#if u.username === app.user?.username}You are clearing your own data, and you will be
											logged out.{/if}
									</p>
									<label>Type <b>{u.username}</b> to confirm<input bind:value={confirmName} autocomplete="off" /></label>
									<div class="row">
										<button class="danger" type="submit" disabled={confirmName.trim().toLowerCase() !== u.username.toLowerCase()}
											>Erase the data</button
										>
										<button type="button" onclick={() => (clearing = null)}>Cancel</button>
									</div>
								</form>
							</td>
						</tr>
					{/if}
				{/each}
			</tbody>
		</table>
	</section>
{/if}
{#if cleared}<p class="muted" role="status">{cleared}'s data is erased. Their next login starts empty.</p>{/if}
{#if error}<div class="error" role="alert">{error}</div>{/if}

<style>
	.acts {
		display: flex;
		gap: 6px;
		flex-wrap: wrap;
	}
	.confirm {
		padding: 8px 0;
	}
</style>
