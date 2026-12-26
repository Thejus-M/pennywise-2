// the photo path of the service worker. Made-up data only.
import 'fake-indexeddb/auto';
import { expect, test, vi } from 'vitest';
vi.mock('$app/manifest', () => ({ immutable: [] }));
vi.mock('$app/env', () => ({ version: 'v1' }));
import * as d from './device.ts';

const on: Record<string, (e: any) => void> = {};
(globalThis as any).self = Object.assign(globalThis, { addEventListener: (n: string, f: any) => (on[n] = f) });
(globalThis as any).location = { origin: 'http://x' };
let net: (url: string) => Promise<Response>;
globalThis.fetch = ((r: Request) => net(new URL(r.url).pathname)) as any;
await import.meta.glob('../service-worker.ts')['../service-worker.ts'](); // by glob: its types are not the page's
const ask = (path: string) => {
	let res!: Promise<Response>; const waits: Promise<unknown>[] = [];
	on.fetch({ request: new Request('http://x' + path), respondWith: (p: any) => (res = p), waitUntil: (p: any) => waits.push(p) });
	return { res, done: () => res.then(() => Promise.all(waits)) };
};
const P = (n: number) => `/api/v1/bills/b${n}/photo`;
const bytesOf = (s: string) => new TextEncoder().encode(s).buffer as ArrayBuffer;

test('S1 offline: a list of saved photos shows every one of them', async () => {
	await d.openDevice();
	await d.enter('asha', 'a long password');
	for (let i = 0; i < 12; i++) await d.setPhoto(P(i), bytesOf('photo ' + i), 'image/png');
	net = async () => { throw new TypeError('offline'); };
	const all = [];
	for (let i = 0; i < 12; i++) { all.push(ask(P(i)).res); await new Promise((r) => setTimeout(r, i % 3)); }
	const got = await Promise.all((await Promise.all(all)).map((r) => (r.type === 'error' ? 'BROKEN' : r.text())));
	expect(got).toEqual(Array.from({ length: 12 }, (_, i) => 'photo ' + i));
});

test('S2 online: photos asked for together are all saved', async () => {
	net = async (u) => { await new Promise((r) => setTimeout(r, 5)); return new Response('new ' + u, { headers: { 'content-type': 'image/png' } }); };
	const all = [];
	for (let i = 20; i < 40; i++) { all.push(ask(P(i))); await new Promise((r) => setTimeout(r, 1)); }
	await Promise.all(all.map((a) => a.done()));
	await d.openDevice();
	expect((await d.photos()).filter((p) => /b[23]\d\//.test(p.path)).length).toBe(20);
});

test('S3 a photo of asha on its way when ravi logs in is not saved for ravi', async () => {
	let send!: () => void;
	net = async (u) => { if (u === P(77)) await new Promise<void>((r) => (send = r)); return new Response(u === P(77) ? 'BILL OF ASHA' : 'x'); };
	const a = ask(P(77));
	await vi.waitFor(() => expect(send).toBeTruthy());
	await d.lock();
	await d.enter('ravi', 'another password');
	await ask(P(78)).res; // ravi opens a photo: the worker opens the device for ravi
	send(); await a.done();
	await d.openDevice();
	const p = await d.getPhoto(P(77));
	expect(p && new TextDecoder().decode(p.data)).toBeNull();
});

test('S4 a new build is activated while a page of the old one is open: its files stay', async () => {
	const kept = new Set(['pw-app-v0', 'pw-app-v1']);
	(globalThis as any).caches = { keys: async () => [...kept], delete: async (k: string) => kept.delete(k) };
	(globalThis as any).clients = { claim: async () => undefined };
	let w!: Promise<unknown>; on.activate({ waitUntil: (p: any) => (w = p) }); await w;
	expect([...kept]).toContain('pw-app-v0');
});
