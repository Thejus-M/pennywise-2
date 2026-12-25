import { beforeEach, expect, test, vi } from 'vitest';
import { modal, settled } from './modal.ts';

const wide = (is: boolean) => (window.matchMedia = vi.fn(() => ({ matches: is })) as any);
function sheet(onclose = vi.fn()) {
	const node = document.createElement('div');
	node.tabIndex = -1;
	node.innerHTML = '<button data-close>x</button><input><button>Save</button>';
	document.body.append(node);
	return { node, onclose, m: modal(node, { onclose }) };
}
const press = (node: Element, key: string, shiftKey = false) => {
	const e = new KeyboardEvent('keydown', { key, shiftKey, bubbles: true, cancelable: true });
	node.dispatchEvent(e);
	return e;
};
const later = () => new Promise((r) => setTimeout(r, 30));
beforeEach(() => {
	document.body.innerHTML = '<button id="opener">Open</button>';
	document.querySelector<HTMLElement>('#opener')!.focus();
	wide(true);
});

test('the focus goes in, stays in and comes back; the page behind does not scroll', async () => {
	const { node, m } = sheet();
	document.body.append(node); // as `portal` does it
	await later();
	const [x, input, save] = node.children as any as HTMLElement[];
	expect(document.activeElement).toBe(input);
	expect(document.body.style.overflow).toBe('hidden');
	save.focus();
	expect(press(save, 'Tab').defaultPrevented).toBe(true);
	expect(document.activeElement).toBe(x);
	press(x, 'Tab', true);
	expect(document.activeElement).toBe(save);
	m.destroy();
	expect(document.activeElement!.id).toBe('opener');
	expect(document.body.style.overflow).toBe('');
});

test('Esc closes', () => {
	const { node, onclose, m } = sheet();
	press(node.children[1], 'Escape');
	expect(onclose).toHaveBeenCalledTimes(1);
	m.destroy();
});

test('on a phone Back closes the upper sheet only, and the page never hears of it', async () => {
	wide(false);
	const page = vi.fn();
	window.addEventListener('popstate', page);
	const a = sheet(), b = sheet();
	history.back();
	await later();
	expect(b.onclose).toHaveBeenCalledTimes(1);
	expect(a.onclose).not.toHaveBeenCalled();
	b.m.destroy();
	// Closed by its button: its step goes away, and nothing else closes.
	a.m.destroy();
	await settled();
	expect(history.state?.modal).toBeFalsy();
	expect(page).not.toHaveBeenCalled();
	window.removeEventListener('popstate', page);
});

test('one sheet in place of another: each still closes with one Back', async () => {
	wide(false);
	const a = sheet(), b = sheet();
	a.m.destroy();
	await settled();
	expect(b.onclose).not.toHaveBeenCalled();
	history.back();
	await later();
	expect(b.onclose).toHaveBeenCalledTimes(1);
	b.m.destroy();
	expect(history.state?.modal).toBeFalsy();
});

test('a sheet that asks first stays, and the next Back is for it again', async () => {
	wide(false);
	const page = vi.fn();
	window.addEventListener('popstate', page);
	const { onclose, m } = sheet();
	await later();
	history.back(); // it warns and stays open
	await later();
	expect(onclose).toHaveBeenCalledTimes(1);
	history.back();
	await later();
	expect(onclose).toHaveBeenCalledTimes(2);
	expect(page).not.toHaveBeenCalled();
	m.destroy();
	await later();
	window.removeEventListener('popstate', page);
});
