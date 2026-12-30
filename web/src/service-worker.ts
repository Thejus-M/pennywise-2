// The app itself, saved on the device, so it opens with no server: every page's files, stored
// together when a new build is installed. A build's page and its files always belong together, so
// the saved page never asks for a file that is gone.
// Bill photos are saved too, encrypted (lib/device.ts); with nobody logged in, none are served.
// Every other /api answer passes by: the page keeps its own copy of the data and says how old it is.
import { immutable } from '$app/manifest';
import { version } from '$app/env';
import * as device from '#lib/device.ts';

const sw = self as unknown as ServiceWorkerGlobalScope;
const CACHE = `pw-app-${version}`;
const EXTRA = ['/icon.svg', '/icon-192.png', '/manifest.webmanifest', '/fonts/jbm-nf-Regular.woff2', '/fonts/jbm-nf-Bold.woff2', '/fonts/figtree.woff2'];
const PHOTO = /^\/api\/v1\/bills\/[^/]+\/(photo|photo\/small|items\/\d+\/photo)$/;
/** A PC out of reach often hangs and does not fail: then the saved copy shows after this time. */
const PAGE_WAIT = 1500;
const PHOTO_WAIT = 80;

sw.addEventListener('install', (event) => {
	event.waitUntil(
		(async () => {
			const c = await caches.open(CACHE);
			// All or nothing: a half build would break the app offline. On a failure the old one stays.
			await c.addAll([new Request('/', { cache: 'no-store' }), ...immutable.filter((f) => !f.path.endsWith('.onnx') && !/ort-wasm/.test(f.path)).map((f) => '/' + f.path.replace(/^\//, ''))]);
			await Promise.all(EXTRA.map((f) => c.add(f).catch(() => undefined)));
			await sw.skipWaiting();
		})()
	);
});

sw.addEventListener('activate', (event) => {
	event.waitUntil(
		(async () => {
			// An open page of the build before this one still asks for its files: that cache stays.
			// The bill reader's models are another cache (lib/read/here.ts): they stay.
			const old = (await caches.keys()).filter((k) => k.startsWith('pw-app-') && k !== CACHE);
			const before = old.at(-1);
			for (const k of old) if (k !== before) await caches.delete(k);
			await sw.clients.claim();
		})()
	);
});

const after = <T>(ms: number, v: T) => new Promise<T>((ok) => setTimeout(() => ok(v), ms));

async function photo(event: FetchEvent, path: string): Promise<Response> {
	const user = await device.current();
	const hit = user ? await device.getPhoto(path, user) : null;
	const saved = () => new Response(hit!.data, { headers: { 'content-type': hit!.type, 'cache-control': 'no-store' } });
	// The photo of a bill never changes, and one that was turned or a poster that changed has another address (`?v=`).
	if (hit && (path.includes('?v=') || !path.includes('/items/'))) return saved();
	const net = fetch(event.request).then(async (res) => {
		if (user && res.ok) {
			const data = await res.clone().arrayBuffer();
			// Somebody else may be logged in by now: this photo is not theirs.
			if ((await device.current())?.name === user.name) await device.setPhoto(path, data, res.headers.get('content-type') ?? 'image/jpeg', undefined, user);
		} else if (user && res.status === 404) await device.dropPhoto(path, user);
		return res;
	});
	event.waitUntil(net.then(() => undefined, () => undefined));
	if (!hit)
		return net.catch(async () => {
			// No server, and only the other size of the photo is saved.
			const [bare, v] = path.split('?');
			const size = bare.endsWith('/small') ? bare.slice(0, -'/small'.length) : /\/bills\/[^/]+\/photo$/.test(bare) ? bare + '/small' : null;
			const other = user && size ? size + (v ? `?${v}` : '') : null;
			const full = other ? await device.getPhoto(other, user!) : null;
			return full ? new Response(full.data, { headers: { 'content-type': full.type, 'cache-control': 'no-store' } }) : Response.error();
		});
	// The saved picture of an item or a film shows at once; a newer one is saved meanwhile. "Log in" and
	// "not there" are real answers when they come in time.
	const got = await Promise.race([net.then((r) => (r.status >= 500 ? null : r), () => null), after(PHOTO_WAIT, null)]);
	return got ?? saved();
}

async function page(req: Request): Promise<Response> {
	const hit = await (await caches.open(CACHE)).match('/');
	const net = fetch(req);
	if (!hit) return net.catch(() => Response.error());
	const got = await Promise.race([net.then((r) => (r.ok ? r : null), () => null), after(PAGE_WAIT, null)]);
	return got ?? hit;
}

sw.addEventListener('fetch', (event) => {
	const req = event.request;
	if (req.method !== 'GET') return;
	const url = new URL(req.url);
	if (url.origin !== location.origin) return;
	if (PHOTO.test(url.pathname) && /^(\?v=[0-9a-f]+)?$/.test(url.search)) return event.respondWith(photo(event, url.pathname + url.search));
	if (url.pathname.startsWith('/api/') || url.pathname === '/_app/version.json') return;
	if (req.mode === 'navigate') return event.respondWith(page(req));
	event.respondWith(
		(async () => {
			const mine = await (await caches.open(CACHE)).match(req, { ignoreVary: true });
			return mine ?? (await caches.match(req, { ignoreVary: true })) ?? fetch(req);
		})()
	);
});

// Card reminders from the server: a short text, no bank, card or amount.
sw.addEventListener('push', (event) => {
	let m: { text?: string; tag?: string } = {};
	try {
		m = event.data?.json() ?? {};
	} catch {
		m = { text: event.data?.text() };
	}
	event.waitUntil(sw.registration.showNotification('Pennywise', { body: m.text || 'A reminder about your cards.', tag: m.tag || 'pennywise', icon: '/icon-192.png', data: { url: '/bills' } }));
});
sw.addEventListener('notificationclick', (event) => {
	event.notification.close();
	const url = (event.notification.data as { url?: string } | null)?.url ?? '/';
	event.waitUntil(
		(async () => {
			const open = (await sw.clients.matchAll({ type: 'window', includeUncontrolled: true })) as WindowClient[];
			const w = open.find((c) => new URL(c.url).origin === location.origin);
			if (w) return void (await w.focus(), await w.navigate(url));
			await sw.clients.openWindow(url);
		})()
	);
});
