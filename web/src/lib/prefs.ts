// Per-device look settings: theme and text size, kept in localStorage.
import { load, save } from '#lib/api.ts';

export type Theme = 'system' | 'dark' | 'light';
export type Size = 's' | 'm' | 'l';

/** The accent colours; tokens.css has the tones of each for both themes. */
export const ACCENTS = [{ id: 'amber', name: 'Amber' }, { id: 'blue', name: 'Blue' }, { id: 'teal', name: 'Teal' }, { id: 'violet', name: 'Violet' }, { id: 'pink', name: 'Pink' }, { id: 'grey', name: 'Grey' }];

export function applyPrefs() {
	const root = document.documentElement;
	const theme = (load('pw.theme') as Theme) || 'system';
	const size = (load('pw.size') as Size) || 'm';
	if (theme === 'system') delete root.dataset.theme;
	else root.dataset.theme = theme;
	const accent = load('pw.accent') || '';
	if (ACCENTS.some((a) => a.id === accent)) root.dataset.accent = accent;
	else delete root.dataset.accent;
	if (size === 'm') delete root.dataset.scale;
	else root.dataset.scale = size;
	if (load('pw.hide') === '1') root.dataset.hide = '';
	else delete root.dataset.hide;
	const meta = document.querySelector('meta[name="theme-color"]');
	meta?.setAttribute('content', getComputedStyle(root).getPropertyValue('--bg').trim() || '#121212');
}

export function setPref(key: 'theme' | 'size' | 'accent', value: string) {
	save(`pw.${key}`, value);
	applyPrefs();
}

export function getPref(key: 'theme' | 'size' | 'accent'): string {
	return load(`pw.${key}`) || { theme: 'system', size: 'm', accent: 'amber' }[key];
}

/** Hide amounts (PS1): blurs every money figure on this device. */
export function amountsHidden(): boolean {
	return load('pw.hide') === '1';
}
export function toggleAmounts(): boolean {
	const on = !amountsHidden();
	save('pw.hide', on ? '1' : '');
	applyPrefs();
	window.dispatchEvent(new Event('pw:amounts'));
	return on;
}

/** Theme change with the circle reveal from the control that was pressed
 *  (or from the centre). Plain swap under reduced motion. */
export function setThemeAnimated(value: string, from?: { clientX?: number; clientY?: number; currentTarget?: EventTarget | null } | null) {
	let x: number | undefined;
	let y: number | undefined;
	const el = from?.currentTarget as HTMLElement | null | undefined;
	if (el?.getBoundingClientRect) {
		const r = el.getBoundingClientRect();
		x = r.left + r.width / 2;
		y = r.top + r.height / 2;
	} else if (from?.clientX != null) {
		x = from.clientX;
		y = from.clientY;
	}
	import('#lib/motion.ts').then(({ revealTheme }) => revealTheme(() => setPref('theme', value), x, y));
}
