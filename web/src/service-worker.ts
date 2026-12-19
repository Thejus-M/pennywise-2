// App shell cache: the page opens at once, also offline. Files are cached
// as they are first fetched; the shell is refreshed from the network on each
// load. /api is never cached here (the page keeps the last snapshot itself).
const sw = self as unknown as ServiceWorkerGlobalScope;
// The app shell and the files the page loads first are stored at install,
// so a cold start on the phone opens from the cache. Hashed build files
// change names on each build, so old ones are simply never asked for.
const CACHE = 'pw-shell-v5';

/** The page and every /_app/ file it names (scripts, styles, preloads). */
async function shellFiles(): Promise<string[]> {
	const out = ['/', '/icon.svg', '/icon-192.png', '/manifest.webmanifest', '/fonts/jbm-nf-Regular.woff2', '/fonts/jbm-nf-Bold.woff2', '/fonts/figtree.woff2'];
	try {
		const html = await (await fetch('/', { cache: 'no-store' })).text();
		for (const m of html.matchAll(/["'](\/_app\/[^"']+)["']/g)) out.push(m[1]);
	} catch {
		/* offline at install: cache as files are fetched */
	}
	return [...new Set(out)];
}

sw.addEventListener('install', (event) => {
	event.waitUntil(
		caches
			.open(CACHE)
			.then(async (c) => {
				for (const f of await shellFiles()) await c.add(f).catch(() => undefined);
			})
			.then(() => sw.skipWaiting())
	);
});

sw.addEventListener('activate', (event) => {
	event.waitUntil(
		caches
			.keys()
			.then((keys) => Promise.all(keys.filter((k) => k !== CACHE).map((k) => caches.delete(k))))
			.then(() => sw.clients.claim())
	);
});

sw.addEventListener('fetch', (event) => {
	const req = event.request;
	if (req.method !== 'GET') return;
	const url = new URL(req.url);
	if (url.origin !== location.origin || url.pathname.startsWith('/api/')) return;
	const put = (res: Response) => {
		if (res.ok) {
			const copy = res.clone();
			caches.open(CACHE).then((c) => c.put(req.mode === 'navigate' ? '/' : req, copy));
		}
		return res;
	};
	if (req.mode === 'navigate') {
		// Cache first: the page opens at once; a fresh copy is fetched behind it for the next launch.
		event.respondWith(
			caches.match('/').then((hit) => {
				const net = fetch(req).then(put);
				if (hit) {
					net.catch(() => undefined);
					return hit;
				}
				return net.catch(() => Response.error());
			})
		);
		return;
	}
	// Hashed build files never change; others are refreshed in the background.
	event.respondWith(
		caches.match(req).then((hit) => {
			const net = fetch(req).then(put);
			return hit ?? net;
		})
	);
});
