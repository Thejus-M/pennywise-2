import { expect, test, vi } from 'vitest';
import { flushSync, mount } from 'svelte';

vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/'), params: {}, status: 200, state: {} } }));
import { install } from '#lib/install.svelte.ts';
import { setChangesFactory } from '#lib/p2/bridge.ts';
import { setTransport } from '#lib/p2/client.ts';
import { store } from '#lib/store.svelte.ts';
import InstallCard from './InstallCard.svelte';

test('the live connection starts after the login page stopped the store', () => {
	let streams = 0;
	setTransport(async () => new Response('{}', { status: 500 }));
	setChangesFactory(() => (streams++, { onmessage: null, onopen: null, onerror: null, close: () => {} }));
	store.stop();
	store.init();
	expect(streams).toBe(1);
	store.stop();
	store.connect();
	expect(streams).toBe(1);
});

test('the install button shows when the browser offers it, and asks once', async () => {
	install.listen();
	mount(InstallCard, { target: document.body });
	flushSync();
	const prompt = vi.fn(async () => {});
	window.dispatchEvent(Object.assign(new Event('beforeinstallprompt'), { prompt, userChoice: Promise.resolve({ outcome: 'accepted' }) }));
	flushSync();
	const b = [...document.querySelectorAll('button')].find((x) => x.textContent?.trim() === 'Install pennywise');
	b!.click();
	await vi.waitFor(() => expect(install.ready).toBe(false));
	expect(prompt).toHaveBeenCalledTimes(1);
});
