// The keyboard of a phone takes the bottom bar away, and only the keyboard does.
import { expect, test } from 'vitest';
import { onKeyboard } from './keyboard.ts';

const size = (w: number, h: number) => { Object.assign(window, { innerWidth: w, innerHeight: h }); window.dispatchEvent(new Event('resize')); };
test('open: a field has the focus and the window got much lower', async () => {
	Object.defineProperty(window, 'visualViewport', { value: null, configurable: true });
	document.body.innerHTML = '<input type="search"><input type="checkbox"><button>x</button>';
	const [field, box] = document.querySelectorAll('input');
	Object.assign(window, { innerWidth: 390, innerHeight: 820 });
	const told: boolean[] = [];
	const stop = onKeyboard((o) => told.push(o));
	field.focus();
	expect(told).toEqual([false]); // a real keyboard: nothing changes
	size(390, 430);
	expect(told.at(-1)).toBe(true);
	size(390, 820); // the Back key closes it, the field keeps the focus
	expect(told.at(-1)).toBe(false);
	size(390, 740); // only the browser's own bar
	expect(told.at(-1)).toBe(false);
	size(820, 390); // turned: low, but as high as it gets
	expect(told.at(-1)).toBe(false);
	box.focus();
	size(390, 430);
	expect(told.at(-1)).toBe(false);
	stop();
});
