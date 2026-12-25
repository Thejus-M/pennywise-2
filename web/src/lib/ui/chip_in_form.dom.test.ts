import { mount, unmount, createRawSnippet } from 'svelte';
import { expect, it } from 'vitest';
import Chip from './Chip.svelte';

it('a chip in a form only picks: it does not send the form', () => {
	const form = document.createElement('form');
	document.body.append(form);
	const c = mount(Chip, { target: form, props: { children: createRawSnippet(() => ({ render: () => '<span>HDFC</span>' })) } });
	expect(form.querySelector('button')!.type).toBe('button');
	void unmount(c);
	form.remove();
});
