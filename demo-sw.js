// The public demo: the normal app with no server. This worker answers what the app asks with recorded
// answers of the demo user (made-up data). Nothing that is typed leaves the browser, and nothing is kept.
const BASE = new URL('./', self.location).pathname; // e.g. /pennywise-2/
let book;
const load = () => (book ??= fetch(BASE + 'data/index.json').then((r) => r.json()).catch((e) => ((book = undefined), Promise.reject(e))));
const json = (body, status = 200) => new Response(JSON.stringify(body), { status, headers: { 'content-type': 'application/json' } });

self.addEventListener('install', () => self.skipWaiting());
self.addEventListener('activate', (e) => e.waitUntil(self.clients.claim()));

// ---- the guided start --------------------------------------------------------
// A new visitor has no bank, then a bank, then payments, then a bill. The browser stops a worker that has
// nothing to do, so what happened is kept in a cache, and how far a fetch is follows from the time alone.
// { bank, has: payments show, job: { at, answered, again }, bill: when the photo came, read: the bill is read }
const NOTE = 'https://demo.invalid/state';
let mem;
async function state() {
	if (!mem) {
		const hit = await (await caches.open('pennywise-demo')).match(NOTE).catch(() => undefined);
		mem = (hit && (await hit.json())) || {};
	}
	const now = Date.now();
	if (mem.job?.answered && !mem.job.over && !mem.job.stopped && now - mem.job.answered >= END) return keep({ has: true, job: { ...mem.job, over: true } });
	if (mem.bill && !mem.read && now - mem.bill > READ.end) return keep({ read: true });
	return mem;
}
async function keep(change, fresh = false) {
	mem = fresh ? change : { ...mem, ...change };
	await (await caches.open('pennywise-demo')).put(NOTE, json(mem));
	return mem;
}
const now = () => {
	// The day of the recording, as in the page.
	const t = new Date(), day = new Date('2026-12-26T00:00:00');
	return new Date(Date.now() - Math.round((new Date(t.getFullYear(), t.getMonth(), t.getDate()) - day) / 864e5) * 864e5).toISOString();
};
const recorded = async (path) => {
	const { answers } = await load();
	const hit = answers[path] ?? answers[Object.keys(answers).find((k) => k.split('?')[0] === path.split('?')[0])];
	return (await fetch(BASE + 'data/' + hit[0])).json();
};

// ---- the fetch: times in ms, from the start or from the answer to the bank's question
const ASK = 3500, END = 13200; // the payments show as the last bank is done
const BANKS = [
	{ id: 'demo-sbi', bank: 'sbi', label: 'SBI', has_login: true, login_saved: true, from: 0, saving: 6500, done: 8000 },
	{ id: 'demo-hdfc', bank: 'hdfc', label: 'HDFC', has_login: true, login_saved: true, from: 1200, saving: 9500, done: 11000 },
	{ id: 'demo-icici', bank: 'icici', label: 'ICICI', has_login: true, login_saved: true, from: 3500, saving: 12000, done: END }
];
async function counts() {
	const { accounts } = await recorded('/views/accounts');
	const { answers } = await load();
	const n = {};
	for (const k of Object.keys(answers)) if (k.startsWith('/views/txns?')) for (const t of (await recorded(k)).txns) n[t.account_id] = (n[t.account_id] ?? 0) + 1;
	return (label) => accounts.filter((a) => a.institution === label).reduce((s, a) => s + (n[a.id] ?? 0), 0);
}
async function jobs(s) {
	const j = s.job;
	if (!j) return [];
	const total = await counts();
	const since = Date.now() - j.at, after = j.answered ? Date.now() - j.answered : -1;
	return BANKS.map((b, i) => {
		const v = { id: `${b.id}-${j.at}`, kind: 'fetch', connector_id: b.id, status: 'running', progress: ['Opening the login page'], need: null, asks: 0, result: null, error: null, screen_seq: 1, logged_in: false, warnings: [] };
		if (j.stopped) return { ...v, status: 'cancelled', screen_seq: 0 };
		if (after >= b.done) {
			const all = total(b.label);
			return { ...v, status: 'done', logged_in: true, progress: ['Done'], result: { added: j.again ? 0 : all, matched: j.again ? all : 0, held: 0 } };
		}
		if (after >= b.saving) return { ...v, status: 'saving', logged_in: true, progress: ['Saving the payments'], screen_seq: 5 };
		if (after >= b.from + 1500) {
			const step = Math.min(4, 2 + Math.floor((after - b.from - 1500) / 1400));
			return { ...v, logged_in: true, screen_seq: step, progress: [['Reading the balance', 'Reading this month', 'Reading the older payments'][step - 2]] };
		}
		if (after >= b.from) return { ...v, progress: [i ? 'Logging in' : 'Checking the code'] };
		if (i) return { ...v, status: 'waiting', progress: [], screen_seq: 0 };
		return since < ASK ? v : { ...v, status: 'need_otp', progress: ['The bank sent a code'], need: { kind: 'otp', digits: 6 }, asks: 1 };
	});
}
const jobsAnswer = async (s) => {
	const all = await jobs(s);
	return { job: all.find((j) => !['done', 'cancelled'].includes(j.status)) ?? all.at(-1) ?? null, jobs: all };
};
/** The page of a bank that does not exist, as the fetch sees it. */
function screen(id, n) {
	const name = BANKS.find((b) => id.startsWith(b.id))?.label ?? '';
	const box = (x, y, w, h, c) => `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="6" fill="${c}"/>`;
	const text = (x, y, t, size = 17, c = '#334') => `<text x="${x}" y="${y}" font-size="${size}" fill="${c}">${t}</text>`;
	let body;
	if (n < 2) body = box(220, 130, 360, 270, '#fff') + text(250, 175, 'Log in', 24) + box(250, 200, 300, 40, '#e8ebf1') + text(262, 226, 'demo.user') + box(250, 255, 300, 40, '#e8ebf1') + text(262, 281, '••••••••') + box(250, 320, 300, 44, '#4a5f8f') + text(368, 348, 'Log in', 17, '#fff');
	else {
		const rows = n < 3 ? 1 : n < 4 ? 5 : 8;
		body = box(40, 100, 720, 80, '#fff') + text(64, 132, 'Savings account', 15, '#667') + text(64, 162, 'A made-up balance', 22);
		for (let i = 0; i < rows; i++) body += box(40, 196 + i * 34, 720, 28, '#fff') + box(56, 206 + i * 34, 60, 8, '#c5ccda') + box(140, 206 + i * 34, 150 + ((i * 67) % 190), 8, '#99a4ba') + box(660, 206 + i * 34, 70, 8, i % 4 ? '#c98f8f' : '#83b594');
	}
	return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 800 480" width="800" height="480" font-family="system-ui,sans-serif"><rect width="800" height="480" fill="#eef0f5"/><rect width="800" height="64" fill="#2f3f66"/>${text(40, 40, `Demo page for ${name}`, 22, '#fff')}${text(560, 40, 'not the real bank', 15, '#c9d2e8')}${body}</svg>`;
}

// ---- the bill: the reader always reads its own sample
const SAMPLE = 'Fresh Mart';
const READ = { load: 1200, prompt: 3600, write: 6200, end: 15000 };
const words = (b) => {
	const rs = (m) => m / 100;
	return JSON.stringify({
		merchant: b.merchant, printed_date: b.bill_on,
		items: b.items.map((i) => ({ description: i.name, qty: i.qty_e6 / 1e6, rate: rs(i.rate_minor), amount: rs(i.amount_minor) })),
		tax_total: b.tax_minor == null ? null : rs(b.tax_minor), total: rs(b.total_minor)
	}, null, 1);
};
function live(b, at) {
	const t = Date.now() - at;
	const step = t < READ.load ? '' : t < READ.prompt ? 'load' : t < READ.write ? 'prompt' : 'write';
	const from = { '': 0, load: READ.load, prompt: READ.prompt, write: READ.write }[step];
	const all = words(b), text = step === 'write' ? all.slice(0, Math.round((all.length * (t - from)) / (READ.end - READ.write - 800))) : '';
	return { stage: step ? 'reading' : 'waiting', text, place: 1, of: 1, behind: '', step, seconds: Math.floor((t - from) / 1000), job: 'bill', model: step ? 'a small model' : '', home: true, why: '', tokens_in: step === 'write' ? 900 : 0, tokens: Math.ceil(text.length / 4), thought: '' };
}

/** What a view shows before its data is there. */
async function view(name, got, s) {
	if (!s.has) {
		if (['/views/categories', '/views/settings', '/views/model_times'].includes(name)) return got;
		const none = Object.fromEntries(Object.entries(got).map(([k, v]) => [k, Array.isArray(v) ? [] : v]));
		return name === '/views/guesses' ? { ...none, fresh: 0, open: 0 } : none;
	}
	if (s.read) return got;
	const bills = name === '/views/bills' ? got.bills : (await recorded('/views/bills')).bills;
	const b = bills.find((x) => x.merchant === SAMPLE);
	if (!b) return got;
	if (name === '/views/bills') {
		const blank = { ...b, state: 'reading', merchant: null, bill_on: null, total_minor: null, tax_minor: null, items: [], charges: [], details: null, link_state: 'none', txn: null, created_at: now() };
		const rest = got.bills.filter((x) => x !== b);
		return { ...got, bills: s.bill ? [blank, ...rest] : rest };
	}
	if (name === '/views/txns') return { ...got, txns: got.txns.map((t) => (t.id === b.txn?.id ? { ...t, bills: 0 } : t)) };
	return got;
}

const NO = () => json({ error: 'demo', message: 'This is the public demo. It keeps no changes.' }, 400);
/** Only these change something, and only in this browser. What was sent is never read. */
async function change(path) {
	const s = await state();
	if (path === '/demo/skip') return json(await keep({ bank: true, has: true, read: true }, true));
	if (path === '/demo/reset') return json(await keep({}, true));
	if (path === '/banks') return json(await keep({ bank: true }));
	if (/^\/banks\/(fetch-many|[^/]+\/fetch)/.test(path)) {
		if (!s.bank) return NO();
		if (!s.job || s.job.over || s.job.stopped) await keep({ job: { at: Date.now(), again: !!s.has } });
		return json({ ...(await jobsAnswer(await state())), not_started: [] });
	}
	if (/^\/jobs\/[^/]+\/answer$/.test(path)) {
		if (s.job && !s.job.answered) await keep({ job: { ...s.job, answered: Date.now() } });
		return json(await jobsAnswer(await state()));
	}
	if (/^\/jobs\/[^/]+\/cancel$/.test(path)) {
		if (s.job && !s.job.over) await keep({ job: { ...s.job, stopped: true } });
		return json(await jobsAnswer(await state()));
	}
	if (path.split('?')[0] === '/bills' && s.has) {
		const b = (await recorded('/views/bills')).bills.find((x) => x.merchant === SAMPLE);
		const here = !!s.bill || !!s.read;
		if (!here) await keep({ bill: Date.now() });
		return json({ id: b.id, here });
	}
	if (/^\/auth\/(away|logout|trouble|uitime)/.test(path)) return json({});
	return NO();
}

async function answer(req, path) {
	if (path.startsWith('/changes')) {
		// One word, then silence: the app waits here for changes.
		const s = new ReadableStream({ start: (c) => c.enqueue(new TextEncoder().encode('event: seq\ndata: 1\n\n')) });
		return new Response(s, { headers: { 'content-type': 'text/event-stream' } });
	}
	if (req.method !== 'GET') return change(path);
	const { answers } = await load();
	const [name, query = ''] = path.split('?');
	const s = await state();
	if (name === '/demo/state') return json({ ...s, txn: s.read ? (await recorded('/views/bills')).bills.find((x) => x.merchant === SAMPLE)?.txn?.id : undefined, asks: (await jobs(s)).some((j) => j.status === 'need_otp') });
	if (name === '/jobs/current') return json(await jobsAnswer(s));
	let m = name.match(/^\/jobs\/([^/]+)\/screen$/);
	if (m) return new Response(screen(m[1], Number(new URLSearchParams(query).get('n')) || 1), { headers: { 'content-type': 'image/svg+xml' } });
	if (name === '/views/banks') {
		const total = s.has && (await counts());
		const banks = s.bank ? BANKS.map(({ from: _f, saving: _s, done: _d, ...b }) => ({ ...b, accounts: [], held: 0, answers_saved: [], last_run: total ? { at: now(), lines: total(b.label), added: total(b.label), matched: 0, held: 0, notes: null } : null })) : [];
		return json({ banks, clipboard: false, ...(await jobsAnswer(s)) });
	}
	if (/^\/banks\/[^/]+\/log$/.test(name)) return json({ logs: [] });
	m = name.match(/^\/bills\/([^/]+)\/live$/);
	if (m) {
		const b = (await recorded('/views/bills')).bills.find((x) => x.id === m[1]);
		if (b?.merchant === SAMPLE && s.bill && !s.read) return json(live(b, s.bill));
		return json({ error: 'not_found', message: 'Not found' }, 404);
	}
	const file = async (hit) => new Response((await fetch(BASE + 'data/' + hit[0])).body, { headers: { 'content-type': hit[1] } });
	const near = answers[path] ? path : Object.keys(answers).find((k) => k.split('?')[0] === name);
	if (!near) return json({ error: 'not_found', message: 'This part is not in the public demo.' }, 404);
	if (!name.startsWith('/views/') || (s.has && s.read && name !== '/views/activity')) return file(answers[near]);
	const got = await view(name, await (await file(answers[near])).json(), s);
	if (name === '/views/activity' && !answers[path] && s.has) {
		const all = await (await file(answers['/views/activity?limit=50&kind=all'] ?? answers[near])).json();
		const q = new URLSearchParams(query);
		const [txn, cmd] = [q.get('txn'), q.get('cmd')];
		const entries = q.get('before') ? [] : all.entries.filter((e) => (!txn || JSON.stringify(e.items ?? []).includes(txn)) && (!cmd || e.cmd_id === cmd));
		return json({ ...all, entries, more: false, next: null });
	}
	return json(got);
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
