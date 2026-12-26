<script lang="ts">
	// The list of sections with a search on top. On a phone it is the page; on a PC it stays at the left.
	import { goto } from '$app/navigation';
	import Icon from '#lib/ui/Icon.svelte';
	import Button from '#lib/ui/Button.svelte';
	import { press } from '#lib/motion.ts';
	import { store } from '#lib/store.svelte.ts';
	import { GROUPS, SECTIONS, findSettings, settingHref } from './index.ts';
	import { settings } from './state.svelte.ts';

	let { current = '', onlogout }: { current?: string; onlogout: () => void } = $props();
	let q = $state('');
	let sel = $state(0);
	let input = $state<HTMLInputElement>();
	const found = $derived(findSettings(q, settings.sections));
	/** Where a result is: a section that is not in the list has the one that leads to it. */
	const nameOf = (id: string) => { const s = SECTIONS.find((x) => x.id === id); return SECTIONS.find((x) => x.id === (s?.under ?? id))?.name ?? ''; };
	const groups = $derived(GROUPS.map((name) => ({ name, list: settings.sections.filter((s) => s.group === name && !s.quiet) })).filter((g) => g.list.length));
	function go(s: (typeof found)[number] | undefined) {
		if (!s) return;
		q = '';
		goto(settingHref(s));
	}
	function keys(e: KeyboardEvent) {
		if (e.key === 'ArrowDown') sel = Math.min(found.length - 1, sel + 1);
		else if (e.key === 'ArrowUp') sel = Math.max(0, sel - 1);
		else if (e.key === 'Enter') go(found[sel]);
		else if (e.key === 'Escape' && q) q = '';
		else return;
		e.preventDefault();
	}
	function slash(e: KeyboardEvent) {
		if (e.key !== '/' || e.ctrlKey || e.metaKey || (e.target as HTMLElement).closest?.('input, textarea, select, [role="dialog"]')) return;
		e.preventDefault();
		input?.focus();
	}
</script>

<svelte:window onkeydown={slash} />

<nav aria-label="Settings" class:side={store.wide}>
	<label class="find">
		<Icon name="search" size={16} />
		<input type="search" bind:this={input} bind:value={q} oninput={() => (sel = 0)} onkeydown={keys} placeholder="Find a setting" aria-label="Find a setting" autocomplete="off" />
	</label>
	{#if q.trim()}
		<ul class="card" aria-label="Settings found">
			{#each found as s, i (s.name)}
				<li><a href={settingHref(s)} class:sel={i === sel} onclick={() => (q = '')} use:press><span class="n">{s.name}</span><span class="s">{nameOf(s.section)}</span></a></li>
			{:else}
				<li class="none" role="status">No setting has that name. Try bank, password or theme.</li>
			{/each}
		</ul>
	{:else}
		{#each groups as g (g.name)}
		<h2 id="g-{g.name}">{g.name}</h2>
		<ul class="card" aria-labelledby="g-{g.name}">
			{#each g.list as s (s.id)}
				{@const now = settings.says(s.id)}
				<li>
					<a href="/settings/{s.id}" class:on={current === s.id} aria-current={current === s.id ? 'page' : undefined} use:press>
						<Icon name={s.icon} size={20} /><span class="n">{s.name}{#if !store.wide}<small>{s.help}</small>{/if}</span>
						{#if now.text}<span class="s" class:ask={now.ask}>{now.text}</span>{/if}
						{#if !store.wide}<Icon name="right" size={16} />{/if}
					</a>
				</li>
			{/each}
		</ul>
		{/each}
		<div class="out">
			<Button onclick={onlogout}>Log out</Button>
			{#if settings.me}<span class="who">{settings.me.username}{settings.me.role === 'admin' ? ' · admin' : ''}</span>{/if}
		</div>
	{/if}
</nav>

<style>
	nav { display: grid; gap: 12px; align-content: start; }
	.find { display: flex; align-items: center; gap: 8px; height: 44px; padding: 0 14px; border-radius: var(--r-md); background: var(--chip); color: var(--dim-2); }
	.find input { flex: 1; min-width: 0; border: 0; background: none; color: var(--fg); font-size: 16px; outline: none; }
	.find:focus-within { box-shadow: 0 0 0 2px var(--focus); }
	h2 { margin: 8px 0 -6px 12px; font-size: 13px; font-weight: 600; color: var(--dim-2); }
	small { display: block; font-size: 13px; font-weight: 400; color: var(--dim-2); }
	.side h2 { margin: 10px 0 -8px 12px; }
	ul { list-style: none; margin: 0; padding: 4px; display: grid; }
	li:not(:last-child) { border-bottom: 1px solid var(--sep); }
	a { display: flex; align-items: center; gap: 12px; min-height: 56px; padding: 6px 12px; border-radius: var(--r-md); color: var(--fg); text-decoration: none; }
	.n { flex: 1; min-width: 0; font-size: 15px; font-weight: 600; }
	.s { font-size: 13px; color: var(--dim-2); }
	.s.ask { color: var(--pending); font-weight: 600; }
	a.on, a.sel { background: var(--accent-container); color: var(--accent-text); }
	a.on .s, a.sel .s { color: inherit; }
	@media (hover: hover) { a:not(.on):hover { background: var(--fill-hover); } }
	.none { padding: 14px 12px; font-size: 14px; color: var(--dim-2); }
	.out { display: flex; align-items: center; gap: 12px; padding: 4px 0; }
	.who { min-width: 0; font-size: 13px; color: var(--dim-2); overflow-wrap: anywhere; }
	.side .find input { font-size: 14px; }
	.side ul { padding: 0; background: none; border: 0; box-shadow: none; gap: 2px; }
	.side li { border: 0; }
	.side a { min-height: 40px; }
	.side .n { font-size: 14px; }
	@media (max-width: 1099px) { .side .s { display: none; } }
</style>
