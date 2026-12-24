import { expect, test } from 'vitest';
import { wayFor } from './install.svelte.ts';

test('each browser gets steps that exist there', () => {
	const ff = 'Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0';
	expect(wayFor(ff, true)).toBe('firefox');
	expect(wayFor(ff.replace('X11; Linux x86_64', 'Android 15; Mobile'), true)).toBe('firefox-phone');
	expect(wayFor('Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X)', true)).toBe('ios');
	expect(wayFor('Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7)', true, true)).toBe('ios');
	expect(wayFor('Mozilla/5.0 (Linux; Android 15) Chrome/143.0 Mobile', true)).toBe('menu');
	expect(wayFor('Mozilla/5.0 (Linux; Android 15) Chrome/143.0 Mobile', false)).toBe('safe');
});
