// Hold to confirm: a slip does nothing, a full hold does it once, and a screen reader can do it too.
import { afterEach, beforeEach, expect, test, vi } from 'vitest';
import { holdConfirm } from '#lib/motion.ts';

let done = 0, short = 0;
let b: HTMLButtonElement, h: ReturnType<typeof holdConfirm>;
const fire = (n: string) => b.dispatchEvent(new MouseEvent(n, { bubbles: true, cancelable: true }));
beforeEach(() => {
	vi.useFakeTimers({ toFake: ['requestAnimationFrame', 'cancelAnimationFrame', 'performance', 'setTimeout'] });
	done = short = 0;
	b = document.createElement('button');
	document.body.append(b);
	h = holdConfirm(b, { onConfirm: () => done++, onShort: () => short++ });
});
afterEach(() => { h.destroy(); b.remove(); vi.useRealTimers(); });

test('a short tap only tells', () => {
	fire('pointerdown'); vi.advanceTimersByTime(200); fire('pointerup'); fire('click'); vi.advanceTimersByTime(2000);
	expect([done, short]).toEqual([0, 1]);
	expect(Number(b.style.getPropertyValue('--hold'))).toBe(0);
});
test('a full hold does it once, and the click at its end does nothing more', () => {
	const clicks = vi.fn(); b.onclick = clicks;
	fire('pointerdown'); vi.advanceTimersByTime(900); fire('pointerup'); fire('click');
	expect([done, short, clicks.mock.calls.length]).toEqual([1, 0, 0]);
});
test('the finger leaves the button: nothing', () => {
	fire('pointerdown'); vi.advanceTimersByTime(300); fire('pointerleave'); vi.advanceTimersByTime(2000);
	expect([done, short]).toEqual([0, 0]);
});
test('a click with no press (a screen reader): the second one does it; an off button never', () => {
	b.click(); expect([done, short]).toEqual([0, 1]);
	b.click(); expect(done).toBe(1);
	b.disabled = true; fire('pointerdown'); vi.advanceTimersByTime(900); expect(done).toBe(1);
});
test('a held Enter does it once: the key does nothing else until it comes up, wherever the focus goes', () => {
	const next = document.createElement('button'), seen: string[] = [];
	document.body.append(next);
	for (const n of ['keydown', 'keyup', 'click']) next.addEventListener(n, () => seen.push(n));
	const key = (t: Element, n: string, o = {}) => t.dispatchEvent(new KeyboardEvent(n, { key: 'Enter', bubbles: true, cancelable: true, ...o }));
	key(b, 'keydown'); vi.advanceTimersByTime(900);
	expect(done).toBe(1);
	key(next, 'keydown', { repeat: true }); next.click(); key(next, 'keyup'); vi.advanceTimersByTime(10);
	expect(seen).toEqual([]);
	key(next, 'keydown'); next.click();
	expect(seen).toEqual(['keydown', 'click']);
	next.remove();
});
