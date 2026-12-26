import { expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { drips, liquid } from './motion.ts';
import { getPref, setPref } from './prefs.ts';
import ThemeButton from './ui/ThemeButton.svelte';

test('the liquid covers all at the start and nothing at the end, and never runs up', () => {
	const late = drips(36, 2);
	const ys = (t: number) => [...liquid(t, late).matchAll(/% ([\d.]+)%/g)].slice(0, 36).map((m) => Number(m[1]));
	expect(Math.max(...ys(0))).toBe(0);
	expect(Math.min(...ys(1))).toBeGreaterThanOrEqual(100);
	for (let i = 1; i <= 30; i++) ys(i / 30).forEach((y, k) => expect(y).toBeGreaterThanOrEqual(ys((i - 1) / 30)[k]));
	expect(new Set(ys(0.5)).size).toBeGreaterThan(20);
});

test('the button changes the theme at once, and says what the next press does', () => {
	vi.stubGlobal('matchMedia', () => ({ matches: false, addEventListener() {}, removeEventListener() {} }));
	setPref('theme', 'dark');
	const app = mount(ThemeButton, { target: document.body });
	flushSync();
	const b = document.querySelector('button')!;
	expect(b.getAttribute('aria-label')).toBe('Light theme');
	b.click();
	flushSync();
	expect(getPref('theme')).toBe('light');
	expect(document.documentElement.dataset.theme).toBe('light');
	expect(b.getAttribute('aria-label')).toBe('Dark theme');
	unmount(app);
	setPref('theme', 'system');
	vi.unstubAllGlobals();
});
