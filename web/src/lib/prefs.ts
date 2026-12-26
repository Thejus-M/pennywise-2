// Per-device look settings: theme and text size, kept in localStorage.
import { load, save } from '#lib/api.ts';
import { pourTheme } from '#lib/motion.ts';
import { isEffect, type EffectId } from '#lib/theme-effects.ts';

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

/** Is the page dark now, by the choice or by the device? */
export function isDark(value = getPref('theme')): boolean {
	return value === 'system' ? !matchMedia('(prefers-color-scheme: light)').matches : value === 'dark';
}

/** How the theme changes on this device. */
export function getEffect(): EffectId {
	const v = load('pw.themeEffect');
	return isEffect(v) ? v : 'splash';
}
export const setEffect = (v: EffectId) => save('pw.themeEffect', v);

/** Change the theme. The effect starts at `from`, the button; with no change to see, nothing moves. */
export function setThemeAnimated(value: string, from: Element | null = document.activeElement?.closest('button, label') ?? null) {
	const apply = () => {
		setPref('theme', value);
		window.dispatchEvent(new Event('pw:theme'));
	};
	if (isDark(value) === isDark()) apply();
	else pourTheme(apply, from, getEffect(), isDark(value));
}
