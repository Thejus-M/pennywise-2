import { expect, test } from 'vitest';
import { PAGES, SECTIONS, wayTo } from './index.ts';

const say = (p: string) => wayTo(p).map((s) => s.name).join(' > ');
test('every page that is not in the menu says where it is', () => {
	expect(say('/settings/records')).toBe('Settings > Privacy and about');
	expect(say('/settings/look')).toBe('Settings');
	expect(say('/people/x1')).toBe('Settings > More pages > People');
	expect(say('/trips/x1')).toBe('Trips');
	for (const p of PAGES) expect(say(p.href)).toBe('Settings > More pages');
	for (const p of ['/', '/bills', '/transactions', '/settings']) expect(say(p)).toBe('');
	// A section that is not in the list names the one that leads to it.
	for (const s of SECTIONS) if (s.quiet) expect(s.under).toBeTruthy();
});
