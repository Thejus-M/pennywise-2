// @ts-nocheck
// Plain JavaScript: it reads the source files with node, which the app's types do not know.
import { globSync, readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

// A colour that does not exist shows as nothing: no error, no warning. So look here.
it('every var(--x) has a value somewhere', () => {
	const all = globSync('src/**/*.{svelte,css,ts,html}').filter((f) => !f.includes('.test.')).map((f) => [f, readFileSync(f, 'utf8')]);
	expect(all.length).toBeGreaterThan(50);
	const known = new Set();
	for (const [, s] of all) {
		for (const m of s.matchAll(/(--[a-z0-9-]+)\s*(?:=|:(?!:))/gi)) known.add(m[1]);
		for (const m of s.matchAll(/['"`](--[a-z0-9-]+)['"`]/gi)) known.add(m[1]);
	}
	const lost = [];
	for (const [f, s] of all) for (const m of s.matchAll(/var\((--[a-z0-9-]+)/gi)) if (!known.has(m[1])) lost.push(`${f}: ${m[1]}`);
	expect(lost).toEqual([]);
});
