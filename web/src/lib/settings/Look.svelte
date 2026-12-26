<script lang="ts">
	import { amounts } from '#lib/amounts.svelte.ts';
	import Segment from '#lib/ui/Segment.svelte';
	import ThemeEffects from './ThemeEffects.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import SettingRow from './SettingRow.svelte';
	import { settings } from './state.svelte.ts';
	import { store } from '#lib/store.svelte.ts';
	import { save } from '#lib/api.ts';
	import { buzz, canVibrate, hapticsOn } from '#lib/motion.ts';
	import { ACCENTS, getPref, setPref, setThemeAnimated, toggleAmounts } from '#lib/prefs.ts';

	let size = $state(getPref('size'));
	let accent = $state(getPref('accent'));
	const hidden = $derived(amounts.hidden);
	let haptics = $state(hapticsOn());
	const touch = matchMedia('(pointer: coarse)').matches;
</script>

<section class="card">
	<h3>Colours</h3>
	<SettingRow id="theme" name="Theme" help="System follows this device.">
		<Segment label="Theme" value={settings.theme} onpick={(v) => { settings.theme = v; setThemeAnimated(v); }} options={[{ id: 'system', label: 'System' }, { id: 'dark', label: 'Dark' }, { id: 'light', label: 'Light' }]} />
	</SettingRow>
	<SettingRow id="accent" name="Accent colour">
		<div class="dots" role="group" aria-label="Accent colour">
			{#each ACCENTS as a (a.id)}<button type="button" aria-pressed={accent === a.id} aria-label={a.name} title={a.name} data-c={a.id} onclick={() => { accent = a.id; setPref('accent', a.id); }}><i></i></button>{/each}
		</div>
	</SettingRow>
	<ThemeEffects />
</section>
<section class="card">
	<h3>Reading and touch</h3>
	<SettingRow id="size" name="Text size">
		<Segment label="Text size" value={size} onpick={(v) => { size = v; setPref('size', v); }} options={[{ id: 's', label: 'Small' }, { id: 'm', label: 'Normal' }, { id: 'l', label: 'Large' }]} />
	</SettingRow>
	<div id="hide"><Switch label="Hide amounts" hint={store.wide ? 'For use near other people. The H key does the same.' : 'For use near other people.'} checked={hidden} onchange={() => toggleAmounts()} /></div>
	{#if touch}
		<div id="vibration"><Switch label="Vibration on taps" hint={canVibrate() ? '' : 'This browser cannot vibrate. Chrome on Android can.'} checked={haptics} onchange={(v) => { haptics = v; save('pw.haptics', v ? '1' : '0'); if (v) buzz('success'); }} /></div>
	{/if}
</section>

<style>
	.dots { display: flex; flex-wrap: wrap; gap: 2px; }
	.dots button { display: grid; place-items: center; width: 44px; height: 44px; border-radius: 50%; }
	.dots i { width: 24px; height: 24px; border-radius: 50%; background: var(--c); }
	.dots [aria-pressed='true'] i { outline: 2px solid var(--fg); outline-offset: 3px; }
	[data-c='amber'] { --c: #e8973a; }
	[data-c='blue'] { --c: #4a86e8; }
	[data-c='teal'] { --c: #27a3a1; }
	[data-c='violet'] { --c: #9474ec; }
	[data-c='pink'] { --c: #e0628f; }
	[data-c='grey'] { --c: #8591a3; }
</style>
