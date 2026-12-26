import { expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { drips, liquid } from './motion.ts';
import { getPref, setPref } from './prefs.ts';
import ThemeButton from './ui/ThemeButton.svelte';

test('the liquid starts at the button, never runs back, and covers every corner at the end', () => {
	const late = drips(180, 2);
	const [x, y, w, h] = [360, 30, 390, 844];
	const reach = Math.hypot(x, h - y);
	const far = (t: number) => [...liquid(t, late, x, y, reach).matchAll(/(-?[\d.]+)px (-?[\d.]+)px/g)].map((m) => Math.hypot(+m[1] - x, +m[2] - y));
	expect(Math.max(...far(0))).toBe(0);
	for (const [cx, cy] of [[0, 0], [w, 0], [0, h], [w, h]]) expect(Math.min(...far(1))).toBeGreaterThan(Math.hypot(cx - x, cy - y));
	for (let i = 1; i <= 30; i++) far(i / 30).forEach((r, k) => expect(r).toBeGreaterThanOrEqual(far((i - 1) / 30)[k] - 0.2));
	expect(new Set(far(0.5).map(Math.round)).size).toBeGreaterThan(15);
	// The last direction meets the first: no cut in the edge.
	expect(Math.abs(late[0] - late.at(-1)!)).toBeLessThan(0.15);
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
