<script lang="ts">
	// Everyone I split with or paid: who owes me, who is settled, and names only in my payments.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { store, M } from '#lib/store.svelte.ts';
	import { press } from '#lib/motion.ts';
	import { day } from '#lib/format.ts';
	import { personInitials, splitColor } from '#lib/split/maths.ts';
	import { between, open, since, type Contact, type Person } from '#lib/people/people.ts';
	import JoinSheet from '#lib/people/JoinSheet.svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import PageHeader from '#lib/ui/PageHeader.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';

	const rs = (n: number) => '₹' + M.formatGrouped(Number(n) || 0);
	const nameOf = (t: any) => M.transactionDisplayName(t, store.merchantNames);
	let q = $state('');
	const fits = (n: string[]) => !q.trim() || n.some((x) => x.toLowerCase().includes(q.trim().toLowerCase()));
	const people = $derived<Person[]>(store.people.filter((p: Person) => fits([p.name, ...p.also])));
	const order = $derived<string[]>(store.people.map((p: Person) => p.name));
	const owing = $derived(people.filter((p) => p.owes > 0.005).sort((a, b) => b.owes - a.owes));
	const clear = $derived(people.filter((p) => p.owes <= 0.005).sort((a, b) => b.lastDate.localeCompare(a.lastDate)));
	const contacts = $derived<Contact[]>(store.contacts.filter((c: Contact) => fits([c.name])));
	const total = $derived(store.people.reduce((a: number, p: Person) => a + p.owes, 0));
	const owers = $derived(store.people.filter((p: Person) => p.owes > 0.005).length);
	let all = $state(false);
	const shown = $derived(all || q.trim() ? contacts.slice(0, 300) : contacts.filter((c) => !c.maybeShop).slice(0, 10));
	let seen = $state<Contact | null>(null);
	let joining = $state<Contact | null>(null);
	const theirs = $derived(seen ? between([seen.name], store.transactions, nameOf) : []);
	const none = $derived(!store.people.length && !store.contacts.length);
	const times = (n: number, w: string) => `${n} ${w}${n === 1 ? '' : 's'}`;
</script>

{#snippet person(p: Person)}
	{@const n = open(p).length}
	<li><a class="row" href="/people/{p.id}" use:press>
		<span class="av" style="--c:{splitColor(p.name, order)}" aria-hidden="true">{personInitials(p.name)}</span>
		<span class="nm">{p.name}<span class="sub">{n ? `${times(n, 'part')} open since ${since(p)}` : p.count ? `${times(p.count, 'split')} · last ${day(p.lastDate)}` : 'No split yet'}</span></span>
		<span class="fig" class:due={n}>{n ? rs(p.owes) : ''}<span class="sub">{n ? 'owes you' : p.count ? 'settled' : ''}</span></span>
	</a></li>
{/snippet}

<main class="pw-page page" class:wide={store.wide}>
	<PageHeader title="People" lead="Everyone you split with or paid." />

	{#if none && store.failed.includes('people')}
		<EmptyState error title="Your people did not load" text="They are safe on the server."><Button onclick={() => store.refresh()}>Try again</Button></EmptyState>
	{:else if store.snap && none}
		<EmptyState title="Nobody here yet" text="Split a payment with a friend, and what they owe you shows here."><Button kind="main" href="/transactions">Pick a payment</Button></EmptyState>
	{:else if store.snap}
		<section class="card pw-card sum">
			<span class="sub">{total > 0.005 ? 'People owe you' : 'Nobody owes you money'}</span>
			<span class="big">{rs(total)}</span>
			{#if owers}<span class="sub">{owers === 1 ? '1 person' : `${owers} people`}</span>{/if}
		</section>
		<input class="q" type="search" placeholder="Search a name" aria-label="Search a name" bind:value={q} autocomplete="off" />
		{#if owing.length}<h2 class="grp">Owes you</h2><ul class="list">{#each owing as p (p.id)}{@render person(p)}{/each}</ul>{/if}
		{#if clear.length}<h2 class="grp">Settled</h2><ul class="list">{#each clear as p (p.id)}{@render person(p)}{/each}</ul>{/if}
		{#if contacts.length}
			<h2 class="grp">Only in your payments</h2>
			<ul class="list">
				{#each shown as c (c.name)}
					<li><button class="row" use:press onclick={() => (seen = c)}>
						<span class="av" aria-hidden="true">{personInitials(c.name)}</span>
						<span class="nm">{c.name}<span class="sub">{times(c.count, 'payment')} · last {day(c.lastDate)}</span></span>
						<span class="fig quiet">{#if c.out}<span>−{rs(c.out)}</span>{/if}{#if c.in}<span class="in">+{rs(c.in)}</span>{/if}</span>
					</button></li>
				{/each}
			</ul>
			{#if shown.length < contacts.length}<div class="more"><Button kind="quiet" onclick={() => (all = true)}>Show all {contacts.length}</Button></div>{/if}
		{/if}
		{#if q.trim() && !owing.length && !clear.length && !contacts.length}<p class="none">No name like “{q.trim()}”.</p>{/if}
	{/if}
</main>

{#if joining}
	<JoinSheet who={{ name: joining.name }} onclose={() => (joining = null)} />
{:else if seen}
	<Sheet title={seen.name} sub="{times(seen.count, 'payment')} · you paid {rs(seen.out)}, you got {rs(seen.in)}" onclose={() => (seen = null)}>
		<ul class="pays">{#each theirs.slice(0, 60) as t (t.id)}<li><span>{day(t.date)}</span><span class="what">{store.txnNotes[t.id] || t.subcategory || t.category || 'No category'}</span><span class="num">{t.amount < 0 ? '−' : '+'}{rs(Math.abs(t.amount))}</span></li>{/each}</ul>
		{#snippet foot()}
			{#if store.people.length}<Button onclick={() => { joining = seen; seen = null; }}>Join with a person</Button>{/if}
			<Button kind="main" onclick={() => (seen = null)}>Done</Button>
		{/snippet}
	</Sheet>
{/if}

<style>
	.page > :global(:not(header)) { max-width: 900px; }
	.sum { display: grid; gap: 2px; }
	.q { width: 100%; min-height: 44px; margin-top: 12px; padding: 0 16px; border: 0; border-radius: var(--r-pill); background: var(--surface); box-shadow: inset 0 0 0 1px var(--border-normal); color: var(--fg); font: inherit; font-size: 16px; }
	.row { cursor: pointer; transition: background 120ms; }
	@media (hover: hover) { .row:hover { background: var(--raised); } }
	.due { color: var(--pending); }
	.quiet { font-weight: 500; font-size: 13px; color: var(--dim-1); }
	.in { color: var(--credit); }
	.more { margin-top: 8px; }
	.none { color: var(--dim-1); }
	.pays { list-style: none; margin: 0; padding: 0; }
	.pays li { display: grid; grid-template-columns: 64px minmax(0, 1fr) auto; gap: 12px; align-items: center; min-height: 40px; font-size: 14px; }
	.pays li span:first-child, .what { color: var(--dim-1); }
	.what { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
	.list { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
	.row { display: grid; grid-template-columns: auto minmax(0, 1fr) auto; align-items: center; gap: 12px; width: 100%; min-height: 60px; padding: 8px 14px; border: 0; border-radius: var(--r-lg); background: var(--surface); color: var(--fg); font: inherit; text-align: left; text-decoration: none; }
	.av { display: grid; place-items: center; width: 36px; height: 36px; border-radius: 50%; background: color-mix(in srgb, var(--c, var(--dim-2)) 24%, transparent); color: color-mix(in srgb, var(--c, var(--dim-2)) 65%, var(--fg)); font-size: 12px; font-weight: 700; }
	.nm { display: grid; min-width: 0; font-size: 14px; font-weight: 600; overflow-wrap: anywhere; }
	.sub { display: block; color: var(--dim-2); font-size: 12px; font-weight: 400; }
	.fig { display: grid; justify-items: end; font-family: var(--mono); font-size: 14px; font-weight: 700; white-space: nowrap; }
	.fig .sub { font-family: var(--font, inherit); }
	.grp { margin: 24px 0 8px; font-size: 13px; color: var(--dim-1); }
	.card { padding: 16px; margin-top: 16px; }
	.big { font-size: 28px; font-weight: 700; letter-spacing: -0.02em; font-variant-numeric: tabular-nums; }
</style>
