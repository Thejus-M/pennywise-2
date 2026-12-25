<script lang="ts">
	// One person: what they owe me and for what, what they paid back, and the payments between us.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { page } from '$app/state';
	import { goto } from '$app/navigation';
	import { store, M } from '#lib/store.svelte.ts';
	import { day } from '#lib/format.ts';
	import { alike, between, open, reminder, sum, type Part, type Person } from '#lib/people/people.ts';
	import JoinSheet from '#lib/people/JoinSheet.svelte';
	import PaidSheet from '#lib/people/PaidSheet.svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';

	const id = $derived(String(page.params.id));
	const p = $derived<Person | null>(store.people.find((x: Person) => x.id === id) ?? null);
	const rs = (n: number) => '₹' + M.formatGrouped(Number(n) || 0);
	const nameOf = (t: any) => M.transactionDisplayName(t, store.merchantNames);
	const byId = $derived(new Map<string, any>(store.transactions.map((t: any) => [t.id, t])));
	const textOf = (x: Part) => (byId.has(x.txn) ? nameOf(byId.get(x.txn)) : x.text);
	const due = $derived(p ? open(p) : []);
	const paid = $derived(p ? p.parts.filter((x) => x.settled) : []);
	const pays = $derived(p ? between([p.name, ...p.also], store.transactions, nameOf) : []);
	const gave = $derived(sum(pays.filter((t) => t.amount < 0).map((t) => ({ amount: -t.amount }))));
	const got = $derived(sum(pays.filter((t) => t.amount > 0)));
	const maybe = $derived(p ? alike(p.name, [...store.people.filter((x: any) => x.id !== p.id), ...store.contacts]).slice(0, 3) : []);

	let mostPaid = $state(10);
	let mostPays = $state(10);
	let settling = $state<Part[] | null>(null);
	let joining = $state(false);
	let renaming = $state(false);
	let name = $state('');
	let busy = $state(false);

	async function rename(e: SubmitEvent) {
		e.preventDefault();
		const n = name.trim().replace(/\s+/g, ' ');
		if (!p || !n) return;
		if (n === p.name) return void (renaming = false);
		busy = true;
		const ok = await store.renamePerson(p.id, n);
		busy = false;
		if (ok) renaming = false;
	}
	async function remind() {
		if (!p) return;
		const text = reminder(p, rs, textOf);
		try {
			if (navigator.share) return await navigator.share({ text });
			await navigator.clipboard.writeText(text);
			store.toast('The reminder is copied. Paste it in a chat.');
		} catch (e) {
			if ((e as Error).name !== 'AbortError') store.toast('Could not share the reminder here.', 'debit');
		}
	}
</script>

<main class="pw-page page" class:wide={store.wide}>
	{#if p}
		<PageHeader title={p.name} back="/people" backLabel="Back to People" sub={p.also.length ? `Also ${p.also.join(', ')}` : `${p.count} ${p.count === 1 ? 'split' : 'splits'}`}>
			{#snippet actions()}
				<Button kind="quiet" disabled={store.offline} onclick={() => { name = p.name; renaming = true; }}>Rename</Button>
				<Button kind="quiet" disabled={store.offline} onclick={() => (joining = true)}>Join names</Button>
			{/snippet}
		</PageHeader>

		<section class="card pw-card sum">
			<span class="sub">{due.length ? 'Owes you' : 'Owes you nothing'}</span>
			<span class="big">{rs(p.owes)}</span>
			{#if due.length}
				<div class="acts"><Button kind="main" disabled={store.offline} onclick={() => (settling = due)}>{due.length === 1 ? 'Mark paid' : 'Paid all'}</Button><Button onclick={remind}>Send a reminder</Button></div>
			{/if}
		</section>

		{#each maybe as m (m.name)}
			<div class="ask"><span>Is <b>{m.name}</b> the same person?</span><Button small kind="tonal" disabled={store.offline} onclick={() => store.joinPerson(m, p)}>Yes, join</Button></div>
		{/each}

		{#if due.length}
			<h2 class="grp">Not paid back</h2>
			<ul class="list">
				{#each due as x (x.id)}
					<li class="row part"><a class="nm" href="/split/{x.txn}">{textOf(x)}<span class="sub">{day(x.date)} · of {rs(x.of)}</span></a>
						<span class="num amt">{rs(x.amount)}</span><Button small disabled={store.offline} label="Mark {textOf(x)} of {day(x.date)} as paid" onclick={() => (settling = [x])}>Paid</Button></li>
				{/each}
			</ul>
		{/if}
		{#if paid.length}
			<h2 class="grp">Paid back · {rs(sum(paid))}</h2>
			<ul class="list">
				{#each paid.slice(0, mostPaid) as x (x.id)}
					<li class="row part"><a class="nm" href="/split/{x.txn}">{textOf(x)}<span class="sub">{day(x.date)} · {byId.has(x.credit) ? `paid ${day(byId.get(x.credit).date)} by bank` : x.credit ? 'paid by bank' : 'marked as paid'}</span></a>
						<span class="num amt">{rs(x.amount)}</span><Button small kind="quiet" disabled={store.offline} label="{textOf(x)} of {day(x.date)} is not paid" onclick={() => store.unsettlePart(p.name, x.id)}>Not paid</Button></li>
				{/each}
			</ul>
			{#if paid.length > mostPaid}<Button kind="quiet" onclick={() => (mostPaid += 50)}>Show more</Button>{/if}
		{/if}
		{#if pays.length}
			<h2 class="grp">Payments between you</h2>
			<p class="sub">You paid {rs(gave)}, you got {rs(got)}. This does not change what they owe for splits.</p>
			<ul class="list">
				{#each pays.slice(0, mostPays) as t (t.id)}
					<li class="row pay"><span class="nm">{store.noteOf(t) || t.subcategory || t.category || 'No category'}<span class="sub">{day(t.date)} · {nameOf(t)}</span></span><span class="num amt" class:in={t.amount > 0}>{t.amount < 0 ? '−' : '+'}{rs(Math.abs(t.amount))}</span></li>
				{/each}
			</ul>
			{#if pays.length > mostPays}<Button kind="quiet" onclick={() => (mostPays += 50)}>Show more</Button>{/if}
		{/if}
		{#if p.also.length}
			<h2 class="grp">Other names</h2>
			<ul class="names">{#each p.also as n (n)}<li>{n}<IconBtn icon="close" label="{n} is someone else" size={15} disabled={store.offline} onclick={() => store.dropName(p.id, n)} /></li>{/each}</ul>
		{/if}
	{:else if store.snap}
		<PageHeader title="People" back="/people" backLabel="Back to People" />
		<EmptyState title="This person is not here" text="The name may be joined with another one."><Button onclick={() => goto('/people')}>See all people</Button></EmptyState>
	{:else}
		<Skeleton rows={6} />
	{/if}
</main>

{#if p && settling}<PaidSheet {p} parts={settling} onclose={() => (settling = null)} />{/if}
{#if p && joining}<JoinSheet who={{ id: p.id, name: p.name }} onclose={() => (joining = false)} />{/if}
{#if p && renaming}
	<Sheet title="Rename {p.name}" sub="The old name still finds this person." onclose={() => (renaming = false)}>
		<form id="rename" onsubmit={rename}><input class="q" bind:value={name} maxlength="60" aria-label="Name" autocomplete="off" /></form>
		{#snippet foot()}<Button kind="quiet" onclick={() => (renaming = false)}>Cancel</Button><Button kind="main" type="submit" form="rename" {busy} disabled={!name.trim()}>Save</Button>{/snippet}
	</Sheet>
{/if}

<style>
	.page > :global(:not(header)) { max-width: 900px; }
	.sum { display: grid; gap: 2px; }
	.acts { display: flex; flex-wrap: wrap; gap: 8px; margin-top: 12px; }
	.ask { display: flex; align-items: center; justify-content: space-between; gap: 12px; margin-top: 8px; padding: 8px 8px 8px 14px; border-radius: var(--r-lg); background: var(--accent-container); color: var(--accent-text); font-size: 14px; }
	.ask span { min-width: 0; overflow-wrap: anywhere; }
	a.nm { color: inherit; text-decoration: none; }
	@media (hover: hover) { a.nm:hover { text-decoration: underline; } }
	.row.part { grid-template-columns: minmax(0, 1fr) auto auto; }
	.row.pay { grid-template-columns: minmax(0, 1fr) auto; }
	.amt { font-size: 14px; font-weight: 600; white-space: nowrap; }
	.in { color: var(--credit); }
	.names { list-style: none; display: flex; flex-wrap: wrap; gap: 8px; margin: 0; padding: 0; }
	.names li { display: flex; align-items: center; gap: 4px; padding-left: 12px; border-radius: var(--r-pill); background: var(--surface); font-size: 13px; }
	.q { width: 100%; min-height: 44px; padding: 0 16px; border: 0; border-radius: var(--r-md); background: var(--surface); box-shadow: inset 0 0 0 1px var(--border-normal); color: var(--fg); font: inherit; font-size: 16px; }
	.list { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; }
	.row { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 12px; width: 100%; min-height: 60px; padding: 8px 14px; border: 0; border-radius: var(--r-lg); background: var(--surface); color: var(--fg); font: inherit; text-align: left; text-decoration: none; }
	@media (pointer: coarse) { a.nm { min-height: 44px; align-content: center; } }
	.nm { display: grid; min-width: 0; font-size: 14px; font-weight: 600; overflow-wrap: anywhere; }
	.sub { display: block; color: var(--dim-2); font-size: 12px; font-weight: 400; }
	.grp { margin: 24px 0 8px; font-size: 13px; color: var(--dim-1); }
	.card { padding: 16px; margin-top: 16px; }
	.big { font-size: 28px; font-weight: 700; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
</style>
