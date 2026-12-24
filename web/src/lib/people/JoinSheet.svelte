<script lang="ts">
	// Join two names of one person. From a person: pick another name that is also them.
	// From a name in my payments: pick the person it belongs to.
	import { store } from '#lib/store.svelte.ts';
	import { personInitials } from '#lib/split/maths.ts';
	import { alike } from './people.ts';
	import Button from '#lib/ui/Button.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';

	let { who, onclose }: { who: { id?: string; name: string }; onclose: () => void } = $props();
	let q = $state('');
	let picked = $state<{ id?: string; name: string } | null>(null);
	let busy = $state(false);
	const every = $derived([...store.people.filter((p: any) => p.id !== who.id), ...(who.id ? store.contacts : [])]);
	const like = $derived(new Set(alike(who.name, every).map((p: any) => p.name)));
	const rows = $derived(every.filter((p: any) => !q.trim() || p.name.toLowerCase().includes(q.trim().toLowerCase())).sort((a: any, b: any) => Number(like.has(b.name)) - Number(like.has(a.name))).slice(0, 60));
	// The page's person keeps the name; a name from my payments goes to the person picked.
	const into = $derived(who.id ? who : picked);
	const from = $derived(who.id ? picked : who);

	async function join() {
		if (!into?.id || !from) return;
		busy = true;
		const ok = await store.joinPerson(from, { id: into.id, name: into.name });
		busy = false;
		if (ok) onclose();
	}
</script>

<Sheet title={who.id ? `Who else is ${who.name}?` : `Who is ${who.name}?`} sub="Their splits and payments come together under one name." {onclose}>
	<input class="q" data-late type="search" placeholder="Search a name" aria-label="Search a name" bind:value={q} autocomplete="off" />
	<ul>
		{#each rows as p (p.id ?? 'c:' + p.name)}
			<li><label class:on={picked?.name === p.name}><input type="radio" name="join" checked={picked?.name === p.name} onchange={() => (picked = { id: p.id, name: p.name })} />
				<span class="av">{personInitials(p.name)}</span><span class="nm">{p.name}</span>
				<span class="hint">{like.has(p.name) ? 'looks alike' : p.id ? '' : 'in your payments'}</span></label></li>
		{:else}
			<li class="hint none">{every.length ? 'No name like that.' : 'You have not split with anyone yet.'}</li>
		{/each}
	</ul>
	{#snippet foot()}
		{#if from && into}<p class="say">All of <b>{from.name}</b> goes to <b>{into.name}</b>. You can undo it until you change one of their splits.</p>{/if}
		<Button kind="quiet" onclick={onclose}>Cancel</Button>
		<Button kind="main" disabled={!picked || store.offline} {busy} onclick={join}>Join</Button>
	{/snippet}
</Sheet>

<style>
	.q { width: 100%; min-height: 44px; padding: 0 16px; border: 0; border-radius: var(--r-pill); background: var(--surface); box-shadow: inset 0 0 0 1px var(--border-normal); color: var(--fg); font: inherit; font-size: 16px; }
	ul { list-style: none; margin: 8px 0 0; padding: 0; display: grid; }
	label { display: flex; align-items: center; gap: 12px; min-height: 48px; padding: 0 8px; border-radius: var(--r-md); cursor: pointer; font-size: 14px; }
	label.on { background: var(--fill-hover); }
	@media (hover: hover) { label:hover { background: var(--fill-hover); } }
	input[type='radio'] { width: 18px; height: 18px; margin: 0; accent-color: var(--accent); }
	.av { display: grid; place-items: center; flex: none; width: 28px; height: 28px; border-radius: 50%; background: var(--track); font-size: 11px; font-weight: 700; }
	.nm { flex: 1; min-width: 0; overflow-wrap: anywhere; }
	.hint { color: var(--dim-2); font-size: 12px; }
	.none { padding: 16px 8px; }
	.say { flex: 1 1 100%; margin: 0; font-size: 13px; color: var(--dim-1); }
</style>
