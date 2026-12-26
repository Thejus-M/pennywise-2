import { expect, test, vi } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { drips, EFFECTS, liquid, OLD_ON_TOP, playEffect } from './theme-effects.ts';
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

test('every effect ends with only the new theme on the screen', () => {
	for (const e of EFFECTS) {
		if (e.id === 'none') continue;
		const fx = document.createElement('div');
		let last: any, layer = '';
		const was = Element.prototype.animate;
		Element.prototype.animate = (() => ({})) as any;
		playEffect(e.id, { w: 390, h: 844, x: 340, y: 40, dark: false, fx, move: (l, frames, ms) => ((layer = l), (last = frames.at(-1)), expect(ms).toBeLessThan(1500), {} as Animation) });
		Element.prototype.animate = was;
		expect(layer, e.id).toBe(OLD_ON_TOP.has(e.id) ? 'old' : 'new');
		if (layer === 'old') continue;
		// The clip of the new look covers the four corners.
		const c = String(last.clipPath);
		const circle = /circle\(([\d.]+)px/.exec(c);
		if (circle) { expect(+circle[1]).toBeGreaterThan(Math.hypot(195, 422)); continue; }
		const p = [...c.matchAll(/(-?[\d.]+)px (-?[\d.]+)px/g)].map((m) => [+m[1], +m[2]]);
		expect(Math.min(...p.map((q) => q[0])), e.id).toBeLessThanOrEqual(0);
		expect(Math.max(...p.map((q) => q[0])), e.id).toBeGreaterThanOrEqual(390);
		expect(Math.min(...p.map((q) => q[1])), e.id).toBeLessThanOrEqual(0);
		expect(Math.max(...p.map((q) => q[1])), e.id).toBeGreaterThanOrEqual(844);
	}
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
