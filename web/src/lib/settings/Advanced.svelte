<script lang="ts">
	// The models of your bills and other small values. The server says what there is and what fits; an admin
	// also gets the ones of the whole server.
	import { onMount } from 'svelte';
	import Button from '#lib/ui/Button.svelte';
	import EmptyState from '#lib/ui/EmptyState.svelte';
	import IconBtn from '#lib/ui/IconBtn.svelte';
	import Skeleton from '#lib/ui/Skeleton.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import { p2 } from '#lib/p2/client.ts';
	import { store } from '#lib/store.svelte.ts';
	import SettingRow from './SettingRow.svelte';

	type Value = string | number | boolean | null;
	type One = { key: string; group: string; name: string; help: string; kind: 'switch' | 'number' | 'text' | 'secret'; value: Value; default: Value; least?: number; most?: number; unit?: string };
	type All = { settings: One[]; fixed: { name: string; value: string }[] };
	type Models = { home: { model: string; photos: boolean; busy: boolean } | null; here: string[] };

	let all = $state<All | null>(null);
	let failed = $state(false);
	let models = $state<Models | null>(null);
	let saving = $state('');
	async function load() {
		failed = false;
		try {
			all = await p2<All>('/tune');
			look();
		} catch {
			failed = !all;
		}
	}
	const look = () => void p2<Models>('/models').then((m) => (models = m)).catch(() => (models = null));
	onMount(load);
	const groups = $derived([...new Set(all?.settings.map((s) => s.group))].map((g) => ({ name: g, rows: all!.settings.filter((s) => s.group === g) })));

	/** False: the server refused it. */
	async function put(s: One, value: Value): Promise<boolean> {
		if (value === s.value && s.kind !== 'secret') return true;
		saving = s.key;
		try {
			all = await p2<All>('/tune', { body: { key: s.key, value } });
			store.toast('Saved. It counts from the next job on.', 'credit');
			if (s.key.startsWith('home_') || s.key === 'ai_photo_models') look();
			return true;
		} catch (e) {
			store.toast((e as Error).message, 'debit');
			return false;
		} finally {
			saving = '';
		}
	}
	function typed(s: One, el: HTMLInputElement) {
		const text = el.value.trim();
		if (s.kind === 'secret') {
			el.value = '';
			if (text) void put(s, text);
			return;
		}
		if (s.kind === 'number' && !text) el.value = String(s.value);
		else void put(s, s.kind === 'number' ? Number(text) : text).then((ok) => ok && (el.value = String(all?.settings.find((x) => x.key === s.key)?.value ?? '')));
	}
	const words = (s: One) => (s.kind === 'switch' ? (s.default ? 'On' : 'Off') : `${s.default === '' ? 'empty' : s.default}${s.unit ? ' ' + s.unit : ''}`);
	const changed = (s: One) => s.default !== null && s.value !== s.default;
</script>

{#if failed}
	<EmptyState error title="This page did not load"><Button onclick={load}>Try again</Button></EmptyState>
{:else if !all}
	<Skeleton rows={6} />
{:else}
	{#if models}
		<section class="card" id="now">
			<h3>Now</h3>
			<dl>
				<div><dt>Home server</dt><dd>{#if models.home}{models.home.model}<small>{models.home.busy ? 'Busy with a job' : 'Free'} · {models.home.photos ? 'reads photos' : 'cannot read photos now'}</small>{:else}Does not answer{/if}</dd></div>
				<div><dt>This computer</dt><dd>{models.here.length ? models.here.join(', ') : 'Ollama does not answer'}</dd></div>
			</dl>
		</section>
	{/if}
	{#each groups as g (g.name)}
		<section class="card">
			<h3>{g.name}</h3>
			{#each g.rows as s (s.key)}
				<SettingRow id={s.key} name={s.name} help={s.help}>
					{#if changed(s)}<IconBtn icon="undo" label="Back to {words(s)}" tip="left" disabled={store.offline} onclick={() => put(s, null)} />{/if}
					{#if s.kind === 'secret' && s.value}<IconBtn icon="close" label="Remove the key" tip="left" disabled={store.offline} onclick={() => put(s, null)} />{/if}
					{#if s.kind === 'switch'}
						<Switch bare checked={s.value === true} label={s.name} disabled={store.offline || saving === s.key} onchange={(on: boolean) => put(s, on)} />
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
			{/each}
		</section>
	{/each}
	<section class="card" id="fixed">
		<h3>Fixed in the program</h3>
		<p class="help">These values can change only with a new version.</p>
		<dl>{#each all.fixed as f (f.name)}<div><dt>{f.name}</dt><dd>{f.value}</dd></div>{/each}</dl>
	</section>
{/if}

<style>
	.ent { display: inline-flex; align-items: center; gap: 8px; }
	input { width: min(240px, 60vw); min-height: 40px; padding: 6px 12px; border: 1px solid var(--border-normal); border-radius: var(--r-md); background: var(--raised); color: inherit; font-size: 14px; }
	.n input { width: 84px; text-align: right; }
	input:focus-visible { outline: 2px solid var(--focus); outline-offset: 1px; }
	.unit { min-width: 26px; color: var(--dim-2); font-size: 13px; }
	dl { margin: 0; display: grid; }
	dl div { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 2px 16px; padding: 9px 0; font-size: 14px; }
	dl div + div { border-top: 1px solid var(--border-normal); }
	dt { color: var(--dim-1); }
	dd { margin: 0; font-weight: 600; overflow-wrap: anywhere; }
	dd small { display: block; color: var(--dim-2); font-weight: 500; }
	@media (pointer: coarse) { input { min-height: 44px; font-size: 16px; } }
</style>
