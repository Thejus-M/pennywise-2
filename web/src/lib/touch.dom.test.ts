import { beforeEach, expect, test, vi } from 'vitest';
import { buzz, buzzResult, touched } from './motion.ts';
import { feel } from './touch.ts';

let vibrate: ReturnType<typeof vi.fn>;
let now = 0;
beforeEach(() => {
	vibrate = vi.fn(() => true);
	Object.defineProperty(navigator, 'vibrate', { value: vibrate, configurable: true });
	now += 100_000;
	vi.spyOn(performance, 'now').mockImplementation(() => now);
	localStorage.clear();
	document.body.innerHTML = '';
});
const at = (html: string, sel: string) => {
	document.body.innerHTML = html;
	return document.querySelector(sel);
};

test('each kind of control has its own feel; plain text has none', () => {
	expect(feel(at('<button><i>x</i></button>', 'i'))).toBe('tap');
	expect(feel(at('<button class="b main">Save</button>', 'button'))).toBe('press');
	expect(feel(at('<button role="switch"></button>', 'button'))).toBe('pick');
	expect(feel(at('<label><input type="checkbox"><b>Asha</b></label>', 'b'))).toBe('pick');
	expect(feel(at('<label><b>Note</b><input type="text"></label>', 'b'))).toBeNull();
	expect(feel(at('<button disabled>x</button>', 'button'))).toBeNull();
	expect(feel(at('<p>text</p>', 'p'))).toBeNull();
});
test('one tap vibrates once, and a result after it is felt', () => {
	buzz('tap');
	buzz('tap'); // the button's own call
	expect(vibrate).toHaveBeenCalledTimes(1);
	buzz('success');
	expect(vibrate).toHaveBeenCalledTimes(2);
	now += 200;
	buzz('tap');
	expect(vibrate).toHaveBeenCalledTimes(3);
});
test('the switch in Settings turns it off', () => {
	localStorage.setItem('pw.haptics', '0');
	buzz('warn');
	expect(vibrate).not.toHaveBeenCalled();
});
test('a message vibrates only soon after a tap', () => {
	touched();
	now += 60_000;
	buzzResult('warn');
	expect(vibrate).not.toHaveBeenCalled();
	touched();
	now += 1_000;
	buzzResult('warn');
	expect(vibrate).toHaveBeenCalledTimes(1);
});
