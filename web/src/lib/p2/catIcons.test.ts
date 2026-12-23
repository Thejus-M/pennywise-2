import { describe, expect, it } from 'vitest';
import { catIconName, hasIcon, seedIcons, spareIcons, SPARE } from './catIcons.ts';

// Every key of the seed (rules/categories/IN.toml), parents and children.
function seedKeys(): string[] {
	const files = import.meta.glob('../../../../rules/categories/IN.toml', { query: '?raw', import: 'default', eager: true });
	const toml = Object.values(files)[0] as string;
	const keys: string[] = [];
	let parent = '';
	for (const line of toml.split('\n')) {
		const top = /^key\s*=\s*"([^"]+)"/.exec(line);
		if (top) {
			parent = top[1];
			keys.push(parent);
			continue;
		}
		for (const m of line.matchAll(/\{\s*key\s*=\s*"([^"]+)"/g)) keys.push(`${parent}.${m[1]}`);
	}
	return keys;
}

describe('category icons', () => {
	const map = seedIcons();
	const keys = seedKeys();

	it('reads every seed key', () => {
		expect(keys.length).toBeGreaterThan(150);
	});
	it('gives every category and subcategory an icon', () => {
		expect(keys.filter((k) => !map[k])).toEqual([]);
	});
	it('draws every named icon', () => {
		expect(Object.values(map).filter((n) => !hasIcon(n))).toEqual([]);
	});
	it('never uses one icon twice', () => {
		const seen = new Map<string, string>();
		const clashes: string[] = [];
		for (const [k, v] of Object.entries(map)) {
			if (seen.has(v)) clashes.push(`${seen.get(v)} and ${k}: ${v}`);
			seen.set(v, k);
		}
		expect(clashes).toEqual([]);
	});
	it('uses names the database accepts', () => {
		expect(Object.values(map).filter((n) => !/^[a-z0-9-]{1,40}$/.test(n))).toEqual([]);
	});
	it('gives a user category a spare icon that no seed category has', () => {
		const next = spareIcons(Object.values(map).filter((n) => !SPARE.includes(n)));
		const got = Array.from({ length: SPARE.length }, next);
		expect(new Set(got).size).toBe(SPARE.length);
		expect(catIconName('', 'food_out.delivery')).toBe(map['food_out.delivery']);
		expect(catIconName('', 'my_own_thing')).toBe('');
	});
});
