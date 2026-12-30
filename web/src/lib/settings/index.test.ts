import { existsSync } from 'node:fs';
import { expect, test } from 'vitest';
import { PAGES, SECTIONS, SETTINGS, findSettings, settingHref } from './index.ts';

const first = (q: string) => findSettings(q)[0]?.name;
test('the words that people use find the setting', () => {
	expect([first('font'), first('otp'), first('dark'), first('lost phone'), first('duplicate'), first('2FA')]).toEqual(['Text size', 'Bank login', 'Theme', 'Sign out other devices', 'Payments saved twice', 'Two-step codes']);
	expect(first('rules')).toBe('Rules'); // a match in the name comes first
	expect(findSettings('qwerty')).toEqual([]);
	expect(findSettings('  ')).toEqual([]);
});
test('a setting that the user cannot open is not found', () => {
	expect(findSettings('invite', SECTIONS.filter((s) => !s.only))).toEqual([]);
});
test('every setting has a section, and one name', () => {
	const ids = new Set(SECTIONS.map((s) => s.id));
	expect(SETTINGS.filter((s) => !ids.has(s.section))).toEqual([]);
	expect(new Set(SETTINGS.map((s) => s.name)).size).toBe(SETTINGS.length);
	expect(settingHref(SETTINGS[0])).toBe('/settings/look#theme');
	expect(existsSync('src/routes/settings/[section]/+page.svelte')).toBe(true);
});
test('the pages outside the side bar are found by name and by use', () => {
	expect(PAGES.map((p) => settingHref(findSettings(p.name)[0]))).toEqual(['/items', '/people', '/vehicles', '/categories', '/recurring', '/activity']);
	expect(first('mileage')).toBe('Vehicles');
	expect(PAGES.every((p) => existsSync(`src/routes${p.href}/+page.svelte`))).toBe(true);
});
