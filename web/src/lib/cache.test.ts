import { describe, expect, it } from 'vitest';
import { cacheGet, cacheSet } from './cache';

// The test runner has no IndexedDB and no localStorage: the cache must
// still answer, with nothing stored, and never throw.
describe('cache without storage', () => {
	it('reads null and writes nothing, without throwing', async () => {
		await expect(cacheSet('k', 'v')).resolves.toBeUndefined();
		await expect(cacheGet('k')).resolves.toBeNull();
	});
});
