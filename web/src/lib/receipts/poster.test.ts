import { expect, it } from 'vitest';
import { store } from '#lib/store.svelte.ts';

it('only a movie ticket with a poster shows one, from the photo it was cut from', () => {
	expect(store.posterUrl({ id: 'a', kind: 'movie', poster: 'page-2' })).toMatch(/bills\/page-2\/items\/999999\/photo$/);
	expect(store.posterUrl({ id: 'a', kind: 'movie', poster: null })).toBe('');
	expect(store.posterUrl({ id: 'a', kind: 'bill', poster: 'a' })).toBe('');
});
