<script lang="ts">
	// The values of one page of Settings that the server keeps, group by group. Every page uses this one part,
	// so a new value of the server always has a place. What is seldom changed is folded.
	import { onMount } from 'svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import { store } from '#lib/store.svelte.ts';
	import SettingRow from './SettingRow.svelte';
	import { changed, tune, type One } from './tune.svelte.ts';

	let { page }: { page: 'ai' | 'banks' | 'server' } = $props();
	onMount(tune.load);
	function typed(s: One, el: HTMLInputElement) {
		const text = el.value.trim();
		if (s.kind === 'secret') {
			el.value = '';
			if (text) void tune.put(s, text);
			return;
		}
		if (s.kind === 'number' && !text) el.value = String(s.value);
		else void tune.put(s, s.kind === 'number' ? Number(text) : text).then((ok) => ok && (el.value = String(tune.value(s.key) ?? '')));
	}
	const words = (s: One) => (s.kind === 'switch' ? (s.default ? 'On' : 'Off') : `${s.default === '' ? 'empty' : s.default}${s.unit ? ' ' + s.unit : ''}`);
	const own = (list: One[]) => list.filter(changed).length;
</script>

{#snippet one(s: One)}
	<SettingRow id={s.key} name={s.name} help={s.help}>
		{#if changed(s)}<IconBtn icon="undo" label="Back to {words(s)}" tip="left" disabled={store.offline} onclick={() => tune.put(s, null)} />{/if}
		{#if s.kind === 'secret' && s.value}<IconBtn icon="close" label="Remove the key" tip="left" disabled={store.offline} onclick={() => tune.put(s, null)} />{/if}
		{#if s.kind === 'switch'}
			<Switch bare checked={s.value === true} label={s.name} disabled={store.offline || tune.saving === s.key} onchange={(on: boolean) => tune.put(s, on)} />
		{:else}
			<span class="ent" class:n={s.kind === 'number'}>
				<input
					type={s.kind === 'number' ? 'number' : s.kind === 'secret' ? 'password' : 'text'}
					inputmode={s.kind === 'number' ? 'numeric' : undefined}
					min={s.least}
					max={s.most}
					value={s.kind === 'secret' ? '' : (s.value ?? '')}
					placeholder={s.kind === 'secret' ? (s.value ? 'Saved' : 'Not set') : ''}
					autocomplete="off"
					spellcheck="false"
					aria-label={s.name}
					disabled={store.offline}
					onchange={(e) => typed(s, e.currentTarget)}
				/>
				{#if s.unit}<span class="unit">{s.unit}</span>{/if}
			</span>
		{/if}
	</SettingRow>
{/snippet}

{#if tune.failed}
	<EmptyState error title="These settings did not load"><Button onclick={tune.load}>Try again</Button></EmptyState>
{:else if !tune.all}
	<Skeleton rows={4} />
{:else}
	{#each tune.groups(page) as g (g.name)}
		<section class="card">
			<h3>{g.name}</h3>
			{#each g.rows as s (s.key)}{@render one(s)}{/each}
			{#if g.fine.length}
				<details>
					<summary>Fine tuning{own(g.fine) ? ` · ${own(g.fine)} changed` : ''}</summary>
					{#each g.fine as s (s.key)}{@render one(s)}{/each}
				</details>
			{/if}
		</section>
	{/each}
{/if}

<style>
	.ent { display: inline-flex; align-items: center; gap: 8px; }
	input { width: min(240px, 60vw); min-height: 40px; padding: 6px 12px; border: 1px solid var(--border-normal); border-radius: var(--r-md); background: var(--raised); color: inherit; font-size: 14px; }
	.n input { width: 84px; text-align: right; }
	input:focus-visible { outline: 2px solid var(--focus); outline-offset: 1px; }
	.unit { min-width: 26px; color: var(--dim-2); font-size: 13px; }
	summary { display: flex; align-items: center; min-height: 44px; color: var(--dim-1); font-size: 14px; font-weight: 600; cursor: pointer; }
	summary::after { content: ''; width: 7px; height: 7px; margin: -4px 4px 0 auto; border: solid var(--dim-2); border-width: 0 2px 2px 0; rotate: 45deg; }
	details[open] > summary::after { rotate: 225deg; margin-top: 4px; }
	@media (pointer: coarse) { input { min-height: 44px; font-size: 16px; } }
</style>
