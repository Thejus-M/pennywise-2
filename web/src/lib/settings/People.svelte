<script lang="ts">
	// For an admin: who has a login on this server. Nobody sees another person's payments.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { onMount } from 'svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import Menu from '#lib/ui/Menu.svelte';
	import Segment from '#lib/ui/Segment.svelte';
	import { day } from '#lib/format.ts';
	import { p2 } from '#lib/p2/client.ts';
	import { store } from '#lib/store.svelte.ts';
	import { settings } from './state.svelte.ts';

	let users = $state<any[] | null>(null);
	let failed = $state(false);
	let role = $state<'person' | 'admin'>('person');
	let invite = $state('');
	let clearing = $state<string | null>(null);
	let typed = $state('');
	const fail = (e: unknown) => store.toast((e as Error).message, 'debit');

	async function load() {
		try {
			users = (await p2<any>('/admin/users')).users;
			failed = false;
		} catch {
			failed = !users;
		}
	}
	onMount(load);
	async function makeInvite() {
		try {
			invite = location.origin + (await p2<any>('/admin/invites', { body: role === 'admin' ? { role } : {} })).path;
		} catch (e) {
			fail(e);
		}
	}
	async function give(share: boolean) {
		try {
			if (share) await navigator.share({ url: invite });
			else {
				await navigator.clipboard.writeText(invite);
				store.toast('Link copied.', 'credit');
			}
		} catch {
			/* the link stands in its box */
		}
	}
	async function setActive(u: string, on: boolean) {
		try {
			await p2(`/admin/users/${encodeURIComponent(u)}/${on ? 'enable' : 'disable'}`, { body: {} });
			await load();
			store.toast(on ? `${u} can log in again.` : `${u} cannot log in. Their data stays.`, 'credit');
		} catch (e) {
			fail(e);
		}
	}
	async function clearUser(u: string) {
		try {
			await p2(`/admin/users/${encodeURIComponent(u)}/clear`, { body: { confirm: typed } });
			clearing = null;
			typed = '';
			store.toast(`All of ${u}'s data is erased.`, 'credit');
		} catch (e) {
			fail(e);
		}
	}
</script>

<section class="card">
	<p class="help">Each person has their own locked vault. You can turn a login off or erase its data. You never see anyone's payments.</p>
	{#if failed}
		<EmptyState error title="The people did not load" text="Nothing changed."><Button onclick={load}>Try again</Button></EmptyState>
	{:else if !users}
		<Skeleton kind="rows" rows={3} />
	{:else}
		<ul class="users">
			{#each users as u (u.username)}
				<li>
					<div class="who">
						<b>{u.username}</b>
						<span class="help">{u.role === 'admin' ? 'Admin' : 'Person'} · {u.state === 'active' ? 'can log in' : 'login off'} · {u.last_login_at ? `last login ${day(u.last_login_at)}` : 'never logged in'}{u.totp ? ' · two-step on' : ''}</span>
					</div>
					{#if u.username !== settings.me?.username}
						<Menu label="More for {u.username}" items={[
							u.state === 'active'
								? { icon: 'lock', label: 'Turn off the login', ask: `${u.username} cannot log in then. Turn off?`, run: () => setActive(u.username, false) }
								: { icon: 'check', label: 'Turn on the login', run: () => setActive(u.username, true) },
							{ icon: 'trash', label: 'Erase all data…', danger: true, run: () => ((clearing = u.username), (typed = '')) }
						]} />
					{/if}
					{#if clearing === u.username}
						<form class="erase" onsubmit={(e) => (e.preventDefault(), typed === u.username && clearUser(u.username))}>
							<p>This erases every payment, account, bank and bill of <b>{u.username}</b>. Nothing brings it back.</p>
							<label class="field">Type {u.username} to confirm<input bind:value={typed} autocomplete="off" autocapitalize="off" spellcheck="false" /></label>
							<span class="buttons"><Button first onclick={() => (clearing = null)}>Cancel</Button><Button type="submit" kind="danger" disabled={typed !== u.username}>Erase all data</Button></span>
						</form>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}
</section>
<section class="card" id="invite">
	<h3>Invite someone</h3>
	<Segment label="What the new person may do" value={role} onpick={(v) => { role = v; invite = ''; }} options={[{ id: 'person', label: 'Person' }, { id: 'admin', label: 'Admin' }]} />
	{#if role === 'admin'}<p class="help">An admin can invite people, turn logins off and erase data.</p>{/if}
	{#if invite}
		<input readonly value={invite} onfocus={(e) => e.currentTarget.select()} aria-label="Invite link" />
		<span class="buttons"><Button kind="main" onclick={() => give(false)}>Copy the link</Button>{#if 'share' in navigator}<Button onclick={() => give(true)}>Share</Button>{/if}</span>
		<p class="help">The link works once, for 72 hours.</p>
	{:else}
		<span><Button onclick={makeInvite}>Make a link</Button></span>
	{/if}
</section>

<style>
	.users { list-style: none; margin: 0; padding: 0; display: grid; }
	.users li { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 8px; min-height: 56px; padding: 8px 0; }
	.users li + li { border-top: 1px solid var(--sep); }
	.who { display: grid; gap: 2px; overflow-wrap: anywhere; }
	.erase { grid-column: 1 / -1; display: grid; gap: 10px; padding: 12px; border-radius: var(--r-md); background: var(--debit-container); }
	.erase p { margin: 0; font-size: 14px; }
</style>
