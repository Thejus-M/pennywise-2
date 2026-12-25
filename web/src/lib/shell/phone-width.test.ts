// A page on a phone is never wider than the screen. A grid with no column of its own grows to its
// widest child (a month bar of 30 months made Transactions 1800px wide), so a page grid says its column.
import { expect, test } from 'vitest';
const files = import.meta.glob(['/src/routes/**/*.svelte', '/src/lib/tokens.css'], { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
test('every page grid limits its column to the screen', () => {
	const bad: string[] = [];
	for (const [f, s] of Object.entries(files)) {
		const css = f.endsWith('.css') ? s : (s.split('<style')[1] ?? '');
		const cols = new Set([...css.matchAll(/(\.[\w-]+) \{[^{}]*grid-template-columns:[^{}]*\}/g)].map((m) => m[1]));
		for (const m of css.matchAll(/(\.(?:feed|page|pw-page|list|wrap)) \{([^{}]*)\}/g)) if (/display: grid/.test(m[2]) && !cols.has(m[1])) bad.push(`${f} ${m[1]}`);
	}
	expect(Object.keys(files).length).toBeGreaterThan(10);
	expect(bad).toEqual([]);
});
