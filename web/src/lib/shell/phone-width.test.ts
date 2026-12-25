// A page on a phone is never wider than the screen. A grid with no column of its own grows to its
// widest child (a month bar of 30 months made Transactions 1800px wide), so a page grid says its column.
import { readFileSync } from 'node:fs';
import { expect, test } from 'vitest';
// The test run gives a .css file as empty text, so this one is read from the disk.
const TOKENS = '/src/lib/tokens.css';
const tokens = readFileSync('src/lib/tokens.css', 'utf8');
const files = import.meta.glob('/src/routes/**/*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
test('every page grid limits its column to the screen', () => {
	const bad: string[] = [];
	for (const [f, s] of Object.entries({ ...files, [TOKENS]: tokens })) {
		const css = f.endsWith('.css') ? s : (s.split('<style')[1] ?? '');
		const cols = new Set([...css.matchAll(/(\.[\w-]+) \{[^{}]*grid-template-columns:[^{}]*\}/g)].map((m) => m[1]));
		for (const m of css.matchAll(/(\.(?:feed|page|pw-page|list|wrap)) \{([^{}]*)\}/g)) if (/display: grid/.test(m[2]) && !cols.has(m[1])) bad.push(`${f} ${m[1]}`);
	}
	expect(Object.keys(files).length).toBeGreaterThan(10);
	expect(bad).toEqual([]);
});
const all = import.meta.glob('/src/**/*.svelte', { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
// A running fetch lay over the More menu: Settings, its last row, could not be seen or tapped.
test('the running fetch never lies over a menu, and nothing that floats hides behind it', () => {
	const z = (s: string, sel: RegExp) => Number(s.match(sel)![1]);
	const dock = z(tokens, /--z-dock: (\d+)/);
	const tab = all['/src/lib/shell/TabBar.svelte'];
	expect(all['/src/lib/shell/FetchDock.svelte']).toContain('z-index: var(--z-dock)');
	expect(z(tab, /\.scrim \{[^}]*z-index: (\d+)/)).toBeGreaterThan(dock);
	expect(z(tab, /\.sheet \{[^}]*z-index: (\d+)/)).toBeGreaterThan(dock);
	const low = Object.entries(all).filter(([f, s]) => /position: fixed[^}]*bottom: calc\((68px|var\(--tabbar-h, 72px\)) \+ (?!var\(--dock-h)/.test(s) && !f.endsWith('TabBar.svelte')).map(([f]) => f);
	expect(low).toEqual([]);
	expect(all['/src/routes/+layout.svelte']).toContain('var(--tabbar-h, 72px) + var(--dock-all, 0px)');
});
