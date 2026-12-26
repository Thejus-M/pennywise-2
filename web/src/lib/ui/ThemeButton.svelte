<script lang="ts">
	// Dark or light with one press (the full choice, with "System", is in Settings, Look).
	import { isDark, setThemeAnimated } from '#lib/prefs.ts';

	let dark = $state(isDark());
	$effect(() => {
		const look = () => (dark = isDark());
		const device = matchMedia('(prefers-color-scheme: light)');
		window.addEventListener('pw:theme', look);
		device.addEventListener('change', look);
		return () => {
			window.removeEventListener('pw:theme', look);
			device.removeEventListener('change', look);
		};
	});
	const label = $derived(dark ? 'Light theme' : 'Dark theme');
</script>

<button type="button" aria-label={label} title={label} onclick={(e) => setThemeAnimated(dark ? 'light' : 'dark', e.currentTarget)}>
	<svg viewBox="0 0 24 24" aria-hidden="true"><path d={dark ? 'M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8zM12 2.5v2M12 19.5v2M2.5 12h2M19.5 12h2M5.3 5.3l1.4 1.4M17.3 17.3l1.4 1.4M5.3 18.7l1.4-1.4M17.3 6.7l1.4-1.4' : 'M20 14.5A8.2 8.2 0 0 1 9.5 4a8.2 8.2 0 1 0 10.5 10.5z'} /></svg>
</button>

<style>
	button { display: grid; place-items: center; width: 44px; height: 44px; padding: 0; border: 0; border-radius: var(--r-lg); background: none; color: var(--dim-1); }
	@media (hover: hover) { button:hover { background: var(--fill-hover); } }
	svg { width: 22px; height: 22px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
</style>
