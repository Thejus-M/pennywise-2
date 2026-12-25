// A fetch that ends while the change stream is away: the page hears it when the stream is back.
/* eslint-disable @typescript-eslint/no-explicit-any */
import { expect, test, vi } from 'vitest';
import { flushSync } from 'svelte';
vi.mock('$app/navigation', () => ({ goto: vi.fn(), afterNavigate: vi.fn(), beforeNavigate: vi.fn(), replaceState: vi.fn(), pushState: vi.fn() }));
vi.mock('$app/state', () => ({ page: { url: new URL('http://x/transactions'), params: {}, status: 200, state: {} } }));
import { api } from '#lib/api.ts';
import { store } from '#lib/store.svelte.ts';
import { BridgeEvents, setChangesFactory } from './bridge.ts';
import { setTransport } from './client.ts';

const wait = (n: number) => new Promise((r) => setTimeout(r, n));
test.each(['done', 'gone'])('the fetch is %s in the gap', async (how) => {
	const job = { id: 'J-' + how, connector_id: 'sbi', status: 'running', progress: ['x'], asks: 0, screen_seq: 0, logged_in: true, warnings: [] };
	let jobs: any[] = [job];
	setTransport(async (u: any) => new Response(JSON.stringify(/jobs\/|fetch-many/.test(String(u)) ? { jobs, not_started: [] } : {}), { headers: { 'content-type': 'application/json' } }));
	setChangesFactory(() => ({ onmessage: null, onopen: null, onerror: null, close() {} }));
	const heard: any[] = [];
	const first = new BridgeEvents();
	first.addEventListener('fetches', (e: any) => heard.push(JSON.parse(e.data)));
	await api.post('/fetch', { ids: ['sbi'], full: false });
	expect(heard.at(-1).rows[0].stage).toBe('running');
	first.close();
	jobs = how === 'done' ? [{ ...job, status: 'done', result: { added: 1 } }] : [];
	await wait(1500); // the page's own look, while nobody listens
	const next = new BridgeEvents();
	next.addEventListener('fetches', (e: any) => heard.push(JSON.parse(e.data)));
	document.dispatchEvent(new Event('visibilitychange'));
	await api.post('/fetch/cancel', { job: '' }); // one more look, as the 4 s watcher does
	await wait(100); flushSync();
	expect(how === 'done' ? heard.at(-1).rows[0].stage : heard.at(-1).lost).toBe(how === 'done' ? 'done' : 1);
	next.close();
	void store;
}, 15000);
