<script lang="ts">
	// Who is in a split: the people split with before, then the persons of the bank payments, or a new name.
	// The one list for the split page, a bill and one item of a bill.
	import { store } from '#lib/store.svelte.ts';
	import { personInitials } from '#lib/split/maths.ts';
	import { day } from '#lib/format.ts';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import Icon from '#lib/ui/Icon.svelte';

	let { on, ontoggle, color = () => 'var(--track)' }: { /** The names picked now. */ on: string[]; ontoggle: (name: string) => void; color?: (name: string) => string } = $props();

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
	const before = $derived([...store.people].sort(byUse).filter(fits));
	const paid = $derived(store.contacts.filter(fits));
	const paidShown = $derived(q || all ? paid.slice(0, 200) : paid.slice(0, MORE));
	// Names added now that no list has yet.
	const fresh = $derived(q ? [] : on.filter((n) => !store.personOf(n)));
	const clean = $derived(query.trim().replace(/\s+/g, ' '));
	const isNew = $derived(!!q && !on.some((n) => low(n) === q) && !store.personOf(clean) && !!store.personName(clean));
	const rows = $derived<{ name: string; add?: boolean; also?: string[] }[]>([...(isNew ? [{ name: clean, add: true }] : []), ...fresh.map((name) => ({ name })), ...before, ...paidShown]);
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
	<li><label class="prow" class:on={yes} class:hi={!!q && at === i} id="{uid}-{i}"><input type="checkbox" checked={yes} onchange={() => pick(p)} /><span class="av" style="--c:{yes ? color(name) : 'var(--track)'}">{personInitials(name)}</span><span class="pname">{name}</span>{#if hint}<span class="hint">{hint}</span>{/if}</label></li>
{/snippet}

<div class="search">
	<Icon name="search" size={18} />
	<input data-late={touch ? '' : undefined} type="search" enterkeyhint="done" autocomplete="off" placeholder="Search or add a name" bind:value={query} onkeydown={key} oninput={() => (at = 0)} aria-label="Search people" maxlength="60" />
</div>
{#if none && store.failed.includes('people')}
	<EmptyState error title="The names did not load" text="You can still type a name."><Button onclick={() => store.refresh()}>Try again</Button></EmptyState>
{/if}
{#if isNew}
	<ul><li><button type="button" class="prow new" class:hi={at === 0} id="{uid}-0" onclick={() => pick(rows[0])}><span class="av plus"><Icon name="plus" size={14} /></span>Add “{clean}”</button></li></ul>
{/if}
{#if fresh.length}
	<ul>{#each fresh as n, i (n)}{@render row({ name: n }, i, 'new')}{/each}</ul>
{/if}
{#if before.length}
	<h3>Split before</h3>
	<ul>{#each before as p, i (p.name)}{@render row(p, i + (isNew ? 1 : 0) + fresh.length, p.count ? `${p.count} ${p.count === 1 ? 'split' : 'splits'}` : '')}{/each}</ul>
{/if}
{#if paidShown.length}
	<h3>From your payments</h3>
	<ul>{#each paidShown as p, i (p.name)}{@render row(p, i + (isNew ? 1 : 0) + fresh.length + before.length, p.lastDate ? day(p.lastDate) : '')}{/each}</ul>
	{#if paidShown.length < paid.length}<Button kind="quiet" onclick={() => (all = true)}>Show all {paid.length}</Button>{/if}
{:else if none && !store.failed.includes('people') && !q}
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
	.first { margin: 14px 0; white-space: normal; }
</style>
