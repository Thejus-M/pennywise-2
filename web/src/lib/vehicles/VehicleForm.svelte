<script lang="ts">
	// Add or change a vehicle. Only the name and the kind are needed. The picture is the user's own photo, or
	// one from the lookup (every colour of the model, then Wikipedia): the button sends the model and nothing else.
	/* eslint-disable @typescript-eslint/no-explicit-any */
	import { untrack } from 'svelte';
	import Button from '#lib/ui/Button.svelte';
	import Icon from '#lib/ui/Icon.svelte';
	import Sheet from '#lib/ui/Sheet.svelte';
	import { net } from '#lib/settings/tune.svelte.ts';
	import { store } from '#lib/store.svelte.ts';
	import { FUELS, KINDS, photoOf, smallPhoto, type Vehicle } from './vehicles.ts';

	let { vehicle = null, onclose, onsaved }: { vehicle?: Vehicle | null; onclose: () => void; onsaved?: (id: string) => void } = $props();
	const v = untrack(() => vehicle);
	let name = $state(v?.name ?? '');
	let kind = $state(v?.kind ?? '');
	let model = $state(v?.model ?? '');
	let plate = $state(v?.plate ?? '');
	let fuel = $state(v?.fuel ?? '');
	let tank = $state(v?.tank_ml ? String(v.tank_ml / 1000) : '');
	let details = $state(!!(v?.plate || v?.fuel || v?.tank_ml || v?.year));
	let year = $state(v?.year ? String(v.year) : '');
	let shown = $state(v ? photoOf(v) : '');
	/** A new picture to save; `null` = no picture; undefined = as it was. */
	let picture = $state.raw<{ blob: Blob; about: string; source: string } | null | undefined>(undefined);
	let found = $state.raw<any[] | null>(null);
	let looking = $state(false);
	let busy = $state(false);
	let error = $state('');
	let fileEl = $state<HTMLInputElement>();
	const about = $derived(picture === undefined ? (v?.about ?? '') : (picture?.about ?? ''));

	async function look() {
		if (!(await net.may('net_vehicles'))) return;
		[looking, error, found] = [true, '', null];
		const asked = model.trim() + kind;
		try {
			const got = await store.lookUpVehicle(model.trim(), kind);
			// Another model or kind by now: these pictures are not of it.
			if (asked === model.trim() + kind) found = got;
		} catch (e) {
			error = (e as Error).message;
		}
		looking = false;
	}
	async function take(x: any) {
		const blob = new Blob([Uint8Array.from(atob(x.image_b64), (c) => c.charCodeAt(0))], { type: x.mime });
		picture = { blob, about: x.about, source: x.source_url };
		shown = `data:${x.mime};base64,${x.image_b64}`;
		found = null;
	}
	async function own(e: Event) {
		const el = e.currentTarget as HTMLInputElement;
		const f = el.files?.[0];
		el.value = '';
		if (!f) return;
		try {
			const blob = await smallPhoto(f);
			picture = { blob, about: '', source: '' };
			const r = new FileReader();
			r.onload = () => (shown = String(r.result));
			r.readAsDataURL(blob);
			error = '';
		} catch {
			error = 'This photo cannot be read. Try another one.';
		}
	}
	const num = (s: string) => (s.trim() ? Number(s.replace(',', '.')) : null);
	async function save(e: Event) {
		e.preventDefault();
		const [litres, y] = [num(tank), num(year)];
		if (!name.trim()) return void (error = 'Type a name, like “My bike”.');
		if (!kind) return void (error = 'Pick car, bike, scooter or other.');
		if (litres !== null && !(litres >= 0.5 && litres <= 500)) return void (error = 'Type the tank in litres, like 5.3.');
		if (y !== null && !(Number.isInteger(y) && y >= 1900 && y <= 2100)) return void (error = 'Type the year, like 2022.');
		[error, busy] = ['', true];
		const f = { name: name.trim(), kind, model: model.trim() || null, plate: plate.trim() || null, fuel: fuel || null, tank_ml: litres === null ? null : Math.round(litres * 1000), year: y };
		try {
			const id = await store.saveVehicle(f, v?.id ?? '', picture);
			onclose();
			onsaved?.(id);
		} catch (x) {
			error = (x as Error).message;
		}
		busy = false;
	}
</script>

<Sheet title={v ? `Change ${v.name}` : 'Add a vehicle'} {onclose}>
	<form id="veh-form" onsubmit={save}>
		<div class="seg" role="group" aria-label="Kind">{#each KINDS as k (k.id)}<button type="button" aria-pressed={kind === k.id} onclick={() => { if (kind !== k.id) found = null; kind = k.id; }}><Icon name={k.icon} size={22} />{k.label}</button>{/each}</div>
		<label>Name<input bind:value={name} maxlength="60" autocomplete="off" placeholder="My bike" /></label>
		<label>Model<input bind:value={model} maxlength="80" autocomplete="off" placeholder="Honda Activa" oninput={() => (found = null)} /></label>
		{#if shown}<figure><img src={shown} alt="The vehicle" />{#if about}<figcaption>{about}</figcaption>{/if}</figure>{/if}
		<div class="acts">
			<Button small icon="search" busy={looking} disabled={!model.trim() || store.offline} onclick={look}>Find a picture</Button>
			<Button small icon="camera" onclick={() => fileEl?.click()}>My own photo</Button>
			{#if shown}<Button small kind="quiet" icon="trash" onclick={() => { picture = null; shown = ''; }}>No picture</Button>{/if}
			<input bind:this={fileEl} type="file" accept="image/*" hidden onchange={own} />
		</div>
		{#if model.trim() && !shown}<p class="hint">“Find a picture” shows the colours of the model. It sends the model and nothing else.</p>{/if}
		{#if found}
			{#if !found.length}<p class="hint" role="status">No picture for this model. Try the maker and the model, like “Honda Activa”.</p>{/if}
			<ul class="found">{#each found as x (x.source_url)}<li><button type="button" onclick={() => take(x)}><img src="data:{x.mime};base64,{x.image_b64}" alt="" /><b>{#if x.colour}<i style="background:{x.colour}"></i>{/if}{x.title}</b>{#if x.what}<small>{x.what}</small>{/if}</button></li>{/each}</ul>
		{/if}
		{#if !details}<div class="acts"><Button small kind="quiet" icon="plus" onclick={() => (details = true)}>Plate, year, fuel, tank</Button></div>{:else}
		<div class="two">
			<label>Number plate<input bind:value={plate} maxlength="20" autocomplete="off" autocapitalize="characters" /></label>
			<label>Year<input bind:value={year} inputmode="numeric" maxlength="4" autocomplete="off" /></label>
			<label>Fuel<select bind:value={fuel}><option value="">Not set</option>{#each FUELS as [id, word] (id)}<option value={id}>{word}</option>{/each}</select></label>
			<label>Tank in litres<input bind:value={tank} inputmode="decimal" autocomplete="off" /></label>
		</div>
		{/if}
		{#if v}<div class="acts"><Button small kind="quiet" icon="trash" disabled={store.offline} onclick={() => { onclose(); void store.removeVehicle(v); }}>Remove {v.name}</Button></div>{/if}
		{#if error}<p class="err" role="alert">{error}</p>{/if}
	</form>
	{#snippet foot()}<Button kind="quiet" onclick={onclose}>Cancel</Button><Button kind="main" type="submit" form="veh-form" {busy} disabled={store.offline}>{v ? 'Save' : 'Add'}</Button>{/snippet}
</Sheet>

<style>
	form { display: grid; grid-template-columns: minmax(0, 1fr); gap: 14px; }
	label { display: grid; gap: 6px; align-content: start; color: var(--dim-1); font-size: 13px; font-weight: 600; }
	input, select { width: 100%; min-width: 0; min-height: 44px; padding: 0 12px; border: 1px solid var(--border-normal); border-radius: var(--r-md); background: var(--surface); color: var(--fg); font: inherit; font-size: 16px; font-weight: 500; }
	input:focus-visible, select:focus-visible { outline: 2px solid var(--focus); outline-offset: 1px; }
	.seg { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 6px; }
	.seg button { display: grid; justify-items: center; gap: 4px; min-height: 64px; padding: 8px 2px; border-radius: var(--r-md); background: var(--chip); font-size: 13px; font-weight: 600; }
	.seg button[aria-pressed='true'] { background: var(--accent-container); color: var(--accent-text); }
	.two { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px 10px; }
	.acts { display: flex; flex-wrap: wrap; gap: 8px; }
	figure { margin: 0; }
	figure img { display: block; width: 100%; max-height: 220px; object-fit: cover; border-radius: var(--r-md); }
	figcaption { margin-top: 6px; color: var(--dim-2); font-size: 13px; line-height: 1.4; }
	.found { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 10px; }
	.found button { display: grid; gap: 4px; width: 100%; padding: 6px; border-radius: var(--r-md); background: var(--chip); text-align: left; font-size: 13.5px; }
	.found img { width: 100%; aspect-ratio: 4 / 3; object-fit: cover; border-radius: var(--r-sm); }
	.found b { display: flex; align-items: center; gap: 6px; }
	.found i { flex: none; width: 12px; height: 12px; border: 1px solid var(--border-normal); border-radius: 50%; }
	.found small, .hint { color: var(--dim-2); font-size: 12.5px; }
	.hint { margin: -6px 0 0; }
	.err { margin: 0; color: var(--debit); font-size: 13px; font-weight: 600; }
</style>
