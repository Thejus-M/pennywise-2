// A module that sends something out asks before the first time, and the answer stays.
import { beforeEach, expect, test } from 'vitest';
import { flushSync, mount, unmount } from 'svelte';
import { setTransport } from '#lib/p2/client.ts';
import { net, tune } from './tune.svelte.ts';
import NetAsk from './NetAsk.svelte';

let value: boolean | null = null;
let app: any;
const wait = () => new Promise((r) => setTimeout(r, 5));
beforeEach(() => {
	if (app) unmount(app);
	document.body.innerHTML = '';
	[value, tune.all, net.ask] = [null, null, null];
	setTransport(async (_u, o) => {
		if (o?.body) value = JSON.parse(String(o.body)).value;
		return new Response(JSON.stringify({ settings: [{ key: 'net_films', page: 'internet', group: 'Modules', fine: false, name: 'Film posters', help: 'The name of the film goes to Wikipedia.', kind: 'module', value, default: null }], fixed: [] }));
	});
	app = mount(NetAsk, { target: document.body });
});
const tap = (t: string) => { ([...document.querySelectorAll('button')].find((b) => b.textContent!.trim() === t) as HTMLElement).click(); };
test('it asks one time, says what goes out, and remembers a yes', async () => {
	const may = net.may('net_films');
	await wait(); flushSync();
	expect(document.body.textContent).toContain('The name of the film goes to Wikipedia.');
	tap('Turn on');
	expect(await may).toBe(true);
	expect(value).toBe(true);
	expect(await net.may('net_films')).toBe(true);
	expect(net.ask).toBeNull();
});
test('a no stays a no: a page does not ask again by itself, a tap on the button does', async () => {
	const may = net.may('net_films', true);
	await wait(); flushSync();
	tap('Keep it off');
	expect([await may, value]).toEqual([false, false]);
	expect(await net.may('net_films', true)).toBe(false);
	const again = net.may('net_films');
	await wait();
	expect(net.ask).toBeTruthy();
	net.ask!.done(null);
	expect(await again).toBe(false);
});
