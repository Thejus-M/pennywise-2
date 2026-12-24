// @ts-nocheck
// Plain JavaScript: it reads the source files with node, which the app's types do not know.
import { globSync, readFileSync } from 'node:fs';
import { expect, it } from 'vitest';

// The same thing must look and act the same on each page: these came back as copies before.
const files = globSync('src/**/*.{svelte,ts}').filter((f) => !f.includes('.test.')).map((f) => [f, readFileSync(f, 'utf8')]);
const having = (re) => files.filter(([, s]) => re.test(s)).map(([f]) => f);

it('no page draws its own .btn: use Button', () => {
	expect(files.length).toBeGreaterThan(50);
	expect(having(/\.btn\b[^;{}]*\{|class="btn\b/)).toEqual([]);
});
it('no pop-up of the browser: use Ask', () => {
	expect(having(/(?<![\w.])(?:confirm|alert)\(/)).toEqual([]);
});
it('only PageHeader and the login write an h1', () => {
	const own = ['PageHeader.svelte', 'Login.svelte', 'routes/transactions/+page.svelte']; // the last is for screen readers only
	expect(having(/<h1\b/).filter((f) => !own.some((o) => f.endsWith(o)))).toEqual([]);
});
it('one of a few: use Segment', () => {
	const own = ['Segment.svelte', 'sections/FilterBar.svelte', 'sections/ShowFilters.svelte']; // the groups of the filter sheet
	expect(having(/role="(tablist|radiogroup)"/).filter((f) => !own.some((o) => f.endsWith(o)))).toEqual([]);
});
it('a pop-up: use Sheet', () => {
	const own = ['CommandPalette.svelte', 'LoginDialog.svelte']; // stands at the top; asks before it closes
	expect(having(/showModal\(/).filter((f) => !own.some((o) => f.endsWith(o)))).toEqual([]);
	expect(having(/svelte-sonner|vaul-svelte/)).toEqual([]);
});
