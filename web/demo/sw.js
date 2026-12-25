// The public demo: the normal app with no server. This worker answers what the app asks with recorded
// answers of the demo user (made-up data). Nothing that is typed leaves the browser, and nothing is kept.
const BASE = new URL('./', self.location).pathname; // e.g. /pennywise-2/
let book;
const load = () => (book ??= fetch(BASE + 'data/index.json').then((r) => r.json()).catch((e) => ((book = undefined), Promise.reject(e))));
const json = (body, status = 200) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (e) => e.waitUntil(self.clients.claim()));

async function answer(req, path) {
	if (path.startsWith('/changes')) {
		// One word, then silence: the app waits here for changes.
		const s = new ReadableStream({ start: (c) => c.enqueue(new TextEncoder().encode('event: seq\ndata: 1\n\n')) });
		return new Response(s, { headers: { 'content-type': 'text/event-stream' } });
	}
	if (req.method !== 'GET') {
		if (/^\/auth\/(away|logout|trouble)/.test(path)) return json({});
		return json({ error: 'demo', message: 'This is the public demo. It keeps no changes.' }, 400);
	}
	const { answers } = await load();
	const file = async (hit) => new Response((await fetch(BASE + 'data/' + hit[0])).body, { headers: { 'content-type': hit[1] } });
	if (answers[path]) return file(answers[path]);
	const [name, query = ''] = path.split('?');
	const near = Object.keys(answers).find((k) => k.split('?')[0] === name);
	if (name === '/views/activity' && near) {
		const got = await (await file(answers['/views/activity?limit=50&kind=all'] ?? answers[near])).json();
		const q = new URLSearchParams(query);
		const [txn, cmd] = [q.get('txn'), q.get('cmd')];
		const entries = q.get('before') ? [] : got.entries.filter((e) => (!txn || JSON.stringify(e.items ?? []).includes(txn)) && (!cmd || e.cmd_id === cmd));
		return json({ ...got, entries, more: false, next: null });
	}
	if (near) return file(answers[near]);
	return json({ error: 'not_found', message: 'This part is not in the public demo.' }, 404);
}

self.addEventListener('fetch', (e) => {
	const url = new URL(e.request.url);
	if (url.origin !== location.origin) return;
	const path = url.pathname;
	if (path.startsWith('/api/v1/')) return e.respondWith(answer(e.request, path.slice(7) + url.search));
	// Every page of the app is the same file.
	if (e.request.mode === 'navigate') return path.startsWith(BASE) ? e.respondWith(fetch(BASE + 'app.html')) : undefined;
	// The app asks for its files from the root; here they lie under the name of the project.
	if (!path.startsWith(BASE) || BASE === '/') return e.respondWith(fetch(BASE + path.replace(/^\//, '')));
});
