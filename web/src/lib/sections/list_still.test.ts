// The day title at the top and the list are one box. Beside each other in a page with a gap, the title moved
// the list by that gap, the list hid the title again, and the rows jumped many times a second.
import { readFileSync } from 'node:fs';
import { expect, test } from 'vitest';

test('the day title at the top stands in one box with the list', () => {
	const s = readFileSync(new URL('./TxnList.svelte', import.meta.url), 'utf8');
	const box = s.indexOf('<div class="whole">');
	const pin = s.indexOf('<div class="pin"');
	const list = s.indexOf('<div class="list"');
	expect(box).toBeGreaterThan(0);
	expect(pin).toBeGreaterThan(box);
	expect(list).toBeGreaterThan(pin);
	// Nothing closes the box between the two, and it sets no gap of its own.
	expect(s.slice(pin, list).split('</div>').length - 1).toBe(s.slice(pin, list).split('<div').length - 1);
	expect(s).not.toMatch(/\.whole\s*\{[^}]*(grid|flex|gap)/);
});
