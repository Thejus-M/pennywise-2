import { readFileSync } from 'node:fs';
import { expect, test } from 'vitest';

// The user's order: no row of a list acts on a sideways finger. Sheets still close with a drag down, and the
// open bill still turns to the next one.
test('no page or row brings the swipe actions back', () => {
	const files = import.meta.glob(['/src/**/*.svelte', '/src/**/*.ts', '/src/**/*.css', '!/src/**/*.test.ts'], { query: '?raw', import: 'default', eager: true }) as Record<string, string>;
	expect(Object.keys(files).length).toBeGreaterThan(100);
	expect(Object.entries(files).filter(([, text]) => /swipeRow|swipe-host|swipe-bg/.test(text)).map(([f]) => f)).toEqual([]);
});

test('a sideways finger is not "back" for the browser', () => {
	const css = readFileSync('src/lib/tokens.css', 'utf8');
	expect(css).toMatch(/html, body \{ overscroll-behavior-x: none; \}/);
});
