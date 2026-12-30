<script lang="ts">
	// Who is in a split: the people split with before, then the persons of the bank payments, or a new name.
	// The one list for the split page, a bill and one item of a bill.
	import { store } from '#lib/store.svelte.ts';
	import { personInitials } from '#lib/split/maths.ts';
	import { day } from '#lib/format.ts';
	import { holdConfirm } from '#lib/motion.ts';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Icon from '#lib/ui/Icon.svelte';

	let { on, ontoggle, color = () => 'var(--track)', first = [] }: { /** The names picked now. */ on: string[]; ontoggle: (name: string) => void; color?: (name: string) => string; /** Shown at the top with no search: who is in this split already ("You" too). */ first?: string[] } = $props();

	const MORE = 12;
	let query = $state('');
	let at = $state(0);
	let all = $state(false);
	const uid = `pp-${Math.random().toString(36).slice(2, 8)}`;
	const low = (s: string) => s.trim().replace(/\s+/g, ' ').toLowerCase();
	const q = $derived(low(query));
	const called = (p: any): string[] => [p.name, ...(p.also ?? [])];
	/** How this person is written in the split now ("ASHA", an other name); '' when not in it. */
	const inAs = (p: any): string => on.find((n) => called(p).some((x) => low(x) === low(n))) ?? '';
	const byUse = (a: any, b: any) => (b.count || 0) - (a.count || 0) || String(b.lastDate).localeCompare(String(a.lastDate));
	const fits = (p: any) => !q || called(p).some((n) => low(n).includes(q));
	const here = $derived<{ name: string; also?: string[] }[]>(first.map((n) => (n === 'You' ? { name: n } : { ...store.personOf(n), name: n })).filter(fits));
	const isHere = (p: any) => here.some((h) => called(h).some((x) => called(p).some((y) => low(x) === low(y))));
	const before = $derived([...store.people].sort(byUse).filter(fits).filter((p) => !isHere(p)));
	const paid = $derived(store.contacts.filter(fits).filter((p: any) => !isHere(p)));
	const paidShown = $derived(q || all ? paid.slice(0, 200) : paid.slice(0, MORE));
	// Names added now that no list has yet.
	const fresh = $derived(q ? [] : on.filter((n) => !store.personOf(n) && !isHere({ name: n })));
	const clean = $derived(query.trim().replace(/\s+/g, ' '));
	const isNew = $derived(!!q && !on.some((n) => low(n) === q) && !store.personOf(clean) && !!store.personName(clean));
	const rows = $derived<{ name: string; add?: boolean; also?: string[] }[]>([...(isNew ? [{ name: clean, add: true }] : []), ...here, ...fresh.map((name) => ({ name })), ...before, ...paidShown]);
	const none = $derived(!store.people.length && !store.contacts.length);

	function pick(r: { name: string; add?: boolean; also?: string[] }) {
		ontoggle(r.add ? store.personName(r.name) : inAs(r) || r.name);
		if (q) query = '';
		at = 0;
	}
	/** Enter puts a person in. It never takes one off: that is a tap. */
	function enter() {
		const r = rows[at];
		if (!q || !r) return;
		if (inAs(r)) return void ((query = ''), (at = 0));
		pick(r);
	}
	// ---- groups: people who often share. One tap puts all of them in.
	const personIn = (m: string) => inAs(store.personOf(m) ?? { name: m });
	const others = (g: any): string[] => [...new Set<string>(g.members.map((m: string) => store.personName(m)).filter(Boolean))];
	const allIn = (g: any) => others(g).every((m) => personIn(m));
	const groups = $derived(store.groups.filter((g: any) => others(g).length && (!q || low(g.name).includes(q))));
	/** The people picked now are a group already. */
	const known = $derived(store.groups.some((g: any) => allIn(g) && others(g).length === on.filter((n) => n !== 'You').length));
	let naming = $state(false);
	let groupName = $state('');
	let editing = $state(false);
	let armed = $state('');
	/** All in: a second tap takes them out again. */
	function useGroup(g: any) {
		const off = allIn(g);
		const names = others(g).map((m) => ({ m, now: personIn(m) })).filter((x) => off || !x.now);
		for (const x of names) ontoggle(x.now || x.m);
		query = '';
	}
	function saveGroup() {
		if (!groupName.trim()) return;
		store.saveGroup(groupName, on.filter((n) => n !== 'You'));
		groupName = '';
		naming = false;
	}
	function dropGroup(name: string) {
		store.deleteGroup(name);
		armed = '';
		if (store.groups.length < 2) editing = false;
	}

	/** "Done" with a full name still in the field: that person is in. */
	export function finish() {
		const r = isNew ? rows[0] : rows.find((x) => called(x).some((n) => low(n) === q));
		if (q && r && !inAs(r)) pick(r);
		query = '';
	}

	function key(e: KeyboardEvent) {
		if (e.key === 'ArrowDown') at = Math.min(rows.length - 1, at + 1);
		else if (e.key === 'ArrowUp') at = Math.max(0, at - 1);
		else if (e.key === 'Enter') {
			enter();
		} else return;
		e.preventDefault();
		document.getElementById(`${uid}-${at}`)?.scrollIntoView({ block: 'nearest' });
	}
	// On a touch screen the list shows first: the keyboard would cover it.
	const touch = typeof matchMedia !== 'undefined' && !matchMedia('(min-width: 900px)').matches;
</script>

{#snippet row(p: { name: string; also?: string[] }, i: number, hint: string)}
	{@const name = p.name}
	{@const yes = !!inAs(p)}
	<li><label class="prow" class:on={yes} class:hi={!!q && at === i} id="{uid}-{i}"><input type="checkbox" checked={yes} onchange={() => pick(p)} /><span class="av" style="--c:{yes ? color(name) : 'var(--track)'}">{name === 'You' ? 'You' : personInitials(name)}</span><span class="pname">{name}</span>{#if hint}<span class="hint">{hint}</span>{/if}</label></li>
{/snippet}

<div class="search">
	<Icon name="search" size={18} />
	<input data-late={touch ? '' : undefined} type="search" enterkeyhint="done" autocomplete="off" placeholder="Search or add a name" bind:value={query} onkeydown={key} oninput={() => (at = 0)} aria-label="Search people" maxlength="60" />
</div>
{#if none && store.failed.includes('people')}
	<EmptyState error title="The names did not load" text="You can still type a name."><Button onclick={() => store.refresh()}>Try again</Button></EmptyState>
{/if}
{#if groups.length}
	<div class="ghead"><h3>Groups</h3><button type="button" class="link" onclick={() => { editing = !editing; armed = ''; }}>{editing ? 'Done' : 'Edit'}</button></div>
	<div class="groups">
		{#each groups as g (g.name)}
			{#if editing}
				<button type="button" class="group" class:armed={armed === g.name} aria-label="Delete the group {g.name}" use:holdConfirm={{ onConfirm: () => dropGroup(g.name), onShort: () => (armed = g.name) }}>{armed === g.name ? `Hold to delete ${g.name}` : g.name}<Icon name="close" size={14} /></button>
			{:else}
				<button type="button" class="group" class:on={allIn(g)} aria-pressed={allIn(g)} title={others(g).join(', ')} onclick={() => useGroup(g)}><Icon name={allIn(g) ? 'check' : 'users'} size={15} />{g.name}<span class="hint">{others(g).length}</span></button>
			{/if}
		{/each}
	</div>
{/if}
{#if !first.length && on.length > 1 && !known && !q}
	{#if naming}
		<!-- svelte-ignore a11y_autofocus -->
		<div class="naming"><input autofocus placeholder="Name of the group" maxlength="40" enterkeyhint="done" bind:value={groupName} aria-label="Name of the group" onkeydown={(e) => { if (e.key === 'Enter') { e.preventDefault(); saveGroup(); } else if (e.key === 'Escape') { e.stopPropagation(); naming = false; } }} /><Button kind="main" disabled={!groupName.trim()} onclick={saveGroup}>Save</Button></div>
	{:else}
		<button type="button" class="prow new" onclick={() => (naming = true)}><span class="av plus"><Icon name="users" size={14} /></span>Save these {on.length} as a group</button>
	{/if}
{/if}
{#if isNew}
	<ul><li><button type="button" class="prow new" class:hi={at === 0} id="{uid}-0" onclick={() => pick(rows[0])}><span class="av plus"><Icon name="plus" size={14} /></span>Add “{clean}”</button></li></ul>
{/if}
{#if here.length}
	<ul>{#each here as p, i (p.name)}{@render row(p, i + (isNew ? 1 : 0), '')}{/each}</ul>
{/if}
{#if fresh.length}
	<ul>{#each fresh as n, i (n)}{@render row({ name: n }, i + here.length, 'new')}{/each}</ul>
{/if}
{#if before.length}
	<h3>Split before</h3>
	<ul>{#each before as p, i (p.name)}{@render row(p, i + (isNew ? 1 : 0) + here.length + fresh.length, p.count ? `${p.count} ${p.count === 1 ? 'split' : 'splits'}` : '')}{/each}</ul>
{/if}
{#if paidShown.length}
	<h3>From your payments</h3>
	<ul>{#each paidShown as p, i (p.name)}{@render row(p, i + (isNew ? 1 : 0) + here.length + fresh.length + before.length, p.lastDate ? day(p.lastDate) : '')}{/each}</ul>
	{#if paidShown.length < paid.length}<Button kind="quiet" onclick={() => (all = true)}>Show all {paid.length}</Button>{/if}
{:else if none && !on.length && first.length < 2 && !store.failed.includes('people') && !q}
	<p class="hint first">Type the name of the first person.</p>
{/if}

<style>
	.search { display: flex; align-items: center; gap: 10px; min-height: 44px; padding: 0 14px; border-radius: var(--r-pill); background: var(--surface); box-shadow: inset 0 0 0 1px var(--border-normal); color: var(--dim-1); }
	.search:focus-within { box-shadow: inset 0 0 0 2px var(--accent); }
	.search input { flex: 1; min-width: 0; border: 0; background: none; color: var(--fg); font: inherit; font-size: 16px; outline: none; }
	h3 { margin: 14px 0 2px; font-size: 12px; font-weight: 600; color: var(--dim-2); }
	ul { list-style: none; margin: 4px 0 0; padding: 0; display: grid; }
	.prow { display: flex; align-items: center; gap: 12px; width: 100%; min-height: 48px; padding: 0 8px; border-radius: var(--r-md); color: var(--fg); font-size: 14px; text-align: left; cursor: pointer; }
	.prow.hi { background: var(--fill-hover); }
	@media (hover: hover) { .prow:hover { background: var(--fill-hover); } }
	.prow input { width: 18px; height: 18px; margin: 0; flex: none; accent-color: var(--accent); }
	.av { display: grid; place-items: center; flex: none; width: 28px; height: 28px; border-radius: 50%; background: var(--c); font-size: 11px; font-weight: 700; color: var(--fg); }
	.prow.on .av { color: #fff; }
	.av.plus { background: var(--accent-container); color: var(--accent-text); }
	.pname { flex: 1; min-width: 0; overflow-wrap: anywhere; }
	.on .pname { font-weight: 600; }
	.new { font-weight: 600; }
	.hint { color: var(--dim-2); font-size: 12px; white-space: nowrap; }
	.ghead { display: flex; align-items: baseline; justify-content: space-between; }
	.link { position: relative; padding: 4px 8px; color: var(--accent-text); font-size: 13px; font-weight: 600; }
	.link::after { content: ''; position: absolute; inset: -8px; }
	.groups { display: flex; flex-wrap: wrap; gap: 8px; margin: 6px 0 4px; }
	.group { display: inline-flex; align-items: center; gap: 8px; max-width: 100%; min-height: 44px; padding: 6px 14px; border-radius: var(--r-pill); background: var(--chip); font-size: 14px; font-weight: 600; text-align: left; overflow-wrap: anywhere; }
	@media (hover: hover) { .group:hover { background: var(--chip-hover); } }
	.group.on { background: var(--accent-container); color: var(--accent-text); }
	.group.armed { background: var(--debit-container); color: var(--debit); }
	.naming { display: flex; gap: 8px; margin-top: 8px; }
	.naming input { flex: 1; min-width: 0; height: 44px; padding: 0 14px; border-radius: var(--r-lg); background: var(--surface); font-size: 16px; }
	.naming input:focus { box-shadow: 0 0 0 2px var(--focus); }
	.first { margin: 14px 0; white-space: normal; }
</style>
