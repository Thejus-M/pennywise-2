import { expect, it } from 'vitest';
import { globSync, readFileSync } from 'node:fs';

// A row of the payments list is a layer of its own: a menu inside it that is only `absolute` lies under the
// rows below. Menus go to the top layer (float.ts) or to <body> (portal.ts).
it('no menu is placed inside the page, where the next row covers it', () => {
	const lost = globSync('src/{lib,routes}/**/*.svelte').filter((f) => /\.(menu|pop|list)\b[^{}]*\{[^}]*position: absolute[^}]*z-index: [1-9]\d/.test(readFileSync(f, 'utf8')));
	expect(lost).toEqual([]);
});
