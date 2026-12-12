<!-- Payees (build step 8): who you pay and who pays you, read from the bank
     text. Give a payee a category once and every payment to it follows. -->
<script lang="ts">
	import { page } from '$app/state';
	import { api, message } from '#lib/api.ts';
	import CatRing from '#lib/CatRing.svelte';
	import CategoryPicker from '#lib/CategoryPicker.svelte';
	import { buzz } from '#lib/haptics.ts';
	import { categoryLabel, ledger, run } from '#lib/ledger.svelte.ts';
	import { inr } from '#lib/money.ts';
	import { app } from '#lib/session.svelte.ts';

	type Payee = {
		id: string;
		name: string;
		category_id: string | null;
		payments: number;
		out_minor: number;
		in_minor: number;
		last_on: string | null;
	};

	let payees = $state<Payee[]>([]);
	let error = $state('');
	let q = $state('');
	let open = $state<string | null>(page.url.searchParams.get('id'));
	let name = $state('');
	let mergeInto = $state('');
	let busy = $state(false);

	$effect(() => {
		void ledger.seq;
		if (app.locked) return;
		api('/views/payees')
			.then((r) => (payees = r.payees))
			.catch((e) => (error = message(e)));
	});

	const shown = $derived(
		q.trim() ? payees.filter((p) => p.name.toLowerCase().includes(q.trim().toLowerCase())) : payees
	);

	function toggle(p: Payee) {
		buzz('tap');
		open = open === p.id ? null : p.id;
		name = p.name;
		mergeInto = '';
	}

	async function act(name: string, args: unknown, done: string) {
		busy = true;
		error = '';
		try {
			await run(name, args, done);
			buzz('select');
		} catch (e) {
			buzz('warn');
			error = (e as Error).message;
		} finally {
			busy = false;
		}
	}
</script>

<h1>Payees</h1>
<p class="muted lead">
	Read from your bank's text. Give a payee a category once: every payment to it, old and new, follows. A category you pick
	on one payment still wins.
</p>

<div class="search">
	<svg class="i" viewBox="0 0 24 24" aria-hidden="true"><circle cx="11" cy="11" r="6.5" /><path d="M20 20l-4.2-4.2" /></svg>
	<input bind:value={q} type="search" placeholder="Find a payee" aria-label="Find a payee" />
</div>

{#if error}<div class="error" role="alert">{error}</div>{/if}

<ul class="list">
	{#each shown as p (p.id)}
		<li class:open={open === p.id}>
			<button class="row" onclick={() => toggle(p)} aria-expanded={open === p.id}>
				<CatRing id={p.category_id} size={40} />
				<span class="main">
					<span class="name">{p.name}</span>
					<span class="muted small">
						{p.payments} {p.payments === 1 ? 'payment' : 'payments'}
						· {p.category_id ? categoryLabel(p.category_id) : 'No rule'}
					</span>
				</span>
				<span class="amount num">{p.out_minor ? inr(-p.out_minor, { short: true, sign: true }) : inr(p.in_minor, { short: true, sign: true })}</span>
			</button>
			{#if open === p.id}
				<div class="edit stack">
					<span class="muted small">Category for every payment to {p.name}</span>
					<CategoryPicker
						value={p.category_id ?? ''}
						direction={p.out_minor >= p.in_minor ? 'out' : 'in'}
						onchange={(v) => act('payee.set_category', { id: p.id, category_id: v || null }, 'Rule saved')}
					/>
					{#if p.category_id}
						<button class="link" disabled={busy} onclick={() => act('payee.set_category', { id: p.id, category_id: null }, 'Rule removed')}>
							Remove the rule
						</button>
					{/if}
					<label>
						Name
						<span class="inline">
							<input bind:value={name} maxlength="80" />
							<button disabled={busy || !name.trim() || name === p.name} onclick={() => act('payee.rename', { id: p.id, name }, 'Renamed')}>Save</button>
						</span>
					</label>
					<label>
						Same payee as
						<span class="inline">
							<select bind:value={mergeInto}>
								<option value="">Pick a payee…</option>
								{#each payees.filter((o) => o.id !== p.id) as o (o.id)}<option value={o.id}>{o.name}</option>{/each}
							</select>
							<button disabled={busy || !mergeInto} onclick={() => act('payee.merge', { from_id: p.id, into_id: mergeInto }, 'Merged')}>Merge</button>
						</span>
					</label>
					<a class="link" href="/txns?q={encodeURIComponent(p.name)}">See payments</a>
				</div>
			{/if}
		</li>
	{:else}
		<li class="empty">
			<p class="empty-title">No payees yet</p>
			<p class="muted">Fetch your bank. Each payment's payee shows here.</p>
		</li>
	{/each}
</ul>

<style>
	.lead {
		max-width: 60ch;
	}
	.search {
		position: relative;
		margin: var(--s-3) 0;
	}
	.search svg {
		position: absolute;
		left: 14px;
		top: 50%;
		transform: translateY(-50%);
		color: var(--muted);
	}
	.search input {
		width: 100%;
		padding-left: 44px;
		border-radius: 999px;
	}
	.list {
		list-style: none;
		margin: 0;
		padding: 0;
	}
	.list > li {
		border-bottom: 1px solid var(--line);
	}
	.row {
		display: flex;
		width: 100%;
		align-items: center;
		gap: var(--s-3);
		min-height: 64px;
		padding: var(--s-2) 0;
		background: none;
		border-radius: 0;
		text-align: left;
		justify-content: flex-start;
	}
	.row:active {
		background: var(--press);
	}
	.main {
		flex: 1;
		min-width: 0;
		display: grid;
		gap: 2px;
	}
	.name {
		font-weight: 650;
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	.edit {
		padding: 0 0 var(--s-4);
	}
	.inline {
		display: flex;
		gap: var(--s-2);
	}
	.inline input,
	.inline select {
		flex: 1;
		min-width: 0;
	}
	.link {
		justify-self: start;
		background: none;
		padding: 0;
		min-height: 40px;
		color: var(--accent-ink);
	}
	.empty {
		border: 0;
		text-align: center;
		padding: var(--s-8) 0;
	}
</style>
