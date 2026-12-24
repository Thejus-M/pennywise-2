<script lang="ts">
	import { amounts } from '#lib/amounts.svelte.ts';
	import Segment from '#lib/ui/Segment.svelte';
	import Switch from '#lib/ui/Switch.svelte';
	import SettingRow from './SettingRow.svelte';
	import { settings } from './state.svelte.ts';
	import { store } from '#lib/store.svelte.ts';
	import { save } from '#lib/api.ts';
	import { buzz, canVibrate, hapticsOn } from '#lib/motion.ts';
	import { getPref, setPref, setThemeAnimated, toggleAmounts } from '#lib/prefs.ts';

	let size = $state(getPref('size'));
	const hidden = $derived(amounts.hidden);
	let haptics = $state(hapticsOn());
	const touch = matchMedia('(pointer: coarse)').matches;
</script>

<section class="card">
	<SettingRow id="theme" name="Theme" help="System follows this device.">
		<Segment label="Theme" value={settings.theme} onpick={(v) => { settings.theme = v; setThemeAnimated(v); }} options={[{ id: 'system', label: 'System' }, { id: 'dark', label: 'Dark' }, { id: 'light', label: 'Light' }]} />
	</SettingRow>
	<SettingRow id="size" name="Text size">
		<Segment label="Text size" value={size} onpick={(v) => { size = v; setPref('size', v); }} options={[{ id: 's', label: 'Small' }, { id: 'm', label: 'Normal' }, { id: 'l', label: 'Large' }]} />
	</SettingRow>
	<div id="hide"><Switch label="Hide amounts" hint={store.wide ? 'For use near other people. The H key does the same.' : 'For use near other people.'} checked={hidden} onchange={() => toggleAmounts()} /></div>
	{#if touch}
		<div id="vibration"><Switch label="Vibration on taps" hint={canVibrate() ? '' : 'This browser cannot vibrate. Chrome on Android can.'} checked={haptics} onchange={(v) => { haptics = v; save('pw.haptics', v ? '1' : '0'); if (v) buzz('success'); }} /></div>
	{/if}
</section>
