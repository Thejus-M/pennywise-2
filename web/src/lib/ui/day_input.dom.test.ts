import { flushSync, mount, tick, unmount } from 'svelte';
import { expect, test, vi } from 'vitest';
import InlineEdit from './InlineEdit.svelte';

const type = (i: HTMLInputElement, v: string) => { i.value = v; i.dispatchEvent(new Event('input', { bubbles: true })); flushSync(); };
const enter = (i: HTMLInputElement) => { i.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true })); flushSync(); };

test.each([
	['date', '2025-12-01', '01-Dec-25', '29-12-25', '2025-12-29'],
	['time', '20:15', '20:15', '9:05 pm', '21:05']
] as const)('a %s is shown, typed and saved in one form', async (kind, value, shown, typed, saved) => {
	const onsave = vi.fn();
	const c = mount(InlineEdit, { target: document.body, props: { value, text: shown, label: 'When', kind, onsave } });
	flushSync();
	const open = async () => { (document.querySelector('button.val') as HTMLButtonElement).click(); await tick(); return document.querySelector('.field input:not([type=date])') as HTMLInputElement; };
	let i = await open();
	expect(i.type).toBe('text');
	expect(i.value).toBe(shown);
	enter(i); // nothing typed: nothing saved
	expect(onsave).not.toHaveBeenCalled();
	await tick();
	i = await open();
	type(i, 'soon');
	enter(i);
	expect(document.querySelector('[role=alert]')?.textContent).toContain('Type a');
	expect(onsave).not.toHaveBeenCalled();
	type(i, typed);
	enter(i);
	expect(onsave).toHaveBeenCalledExactlyOnceWith(saved);
	await unmount(c);
});
