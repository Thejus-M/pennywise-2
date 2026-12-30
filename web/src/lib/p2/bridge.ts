// The bridge: Pennywise 1's screens talk to "/api/..." the way they did with the
// old Python/Rust server. Here each of those calls becomes Pennywise 2 calls
// (/api/v1). The screens stay as they were; only this file knows Pennywise 2.
//
//   api.ts         →  handle(method, path, body)
//   getSnapshot()  →  snapshotText()   (built from Pennywise 2's views)
//   EventSource    →  BridgeEvents     (Pennywise 2's "seq" stream → "snapshot")

/* eslint-disable @typescript-eslint/no-explicit-any */

import { withCameraData } from '#lib/photo-data.ts';
import { loggedOut } from '#lib/auth/fingerprint.ts';
import { isPdf, pdfPages } from '../pdf.ts';
import { askOf } from '#lib/shell/ask.ts';
import { load, save } from '../local.ts';
import { p2, P2Error, setCsrf, newId } from './client.ts';
import { buildSnapshot, OtherUser, failedParts, forgetViews, loadViews, otherThanShown, sameUser, type Views } from './snapshot.ts';
import { runWrite, NotYet } from './writes.ts';

type Any = any;

export class BridgeError extends Error {
	constructor(
		public status: number,
		message: string
	) {
		super(message);
	}
}

// ---- snapshot ---------------------------------------------------------------

let views: Views | null = null;
let snap: Any = null;
let snapText = '';
let snapTag = '';
let building: Promise<void> | null = null;
let dirty = true;
/** Goes up with every change; `builtAt` is where it stood when the shown snapshot began to load. */
let changes = 0;
let builtAt = -1;

function hash(s: string): string {
	let h = 2166136261;
	for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
	return (h >>> 0).toString(36) + '-' + s.length.toString(36);
}

async function rebuild() {
	const at = changes;
	dirty = false; // a change that comes during the load makes it true again
	try {
		views = await loadViews();
	} catch (e) {
		dirty = true;
		throw e;
	}
	builtAt = at;
	snap = buildSnapshot(views);
	snapText = JSON.stringify(snap);
	snapTag = `"${hash(snapText)}"`;
	if (failedParts.length > 0) dirty = true; // ask for the missing parts again next time
	aiSay(views.guesses);
}

async function fresh() {
	const want = changes;
	// A load that began before the last change does not show it: wait for it, then load again.
	if (building) {
		await building;
		if (builtAt >= want) return;
	}
	if (!dirty && snap) return;
	if (!building) building = rebuild().finally(() => (building = null));
	await building;
}

/** Marks the snapshot out of date (a write or a change on the server). */
export function invalidate() {
	changes++;
	dirty = true;
}

/** Pennywise 1's GET /api/snapshot. null: unchanged since `etag`. */
export async function snapshotText(etag: string | null): Promise<{ text: string; etag: string } | null> {
	try {
		await fresh();
	} catch (e) {
		throw asBridge(e);
	}
	if (etag && etag === snapTag) return null;
	return { text: snapText, etag: snapTag };
}

function asBridge(e: unknown): BridgeError {
	if (e instanceof BridgeError) return e;
	if (e instanceof OtherUser) {
		onLoggedOut?.();
		return new BridgeError(401, e.message);
	}
	if (e instanceof P2Error) {
		if (e.status === 401 || e.status === 423) {
			forgetViews();
			onLoggedOut?.();
		}
		return new BridgeError(e.status === 423 ? 401 : e.status, e.message);
	}
	return new BridgeError(0, (e as Error)?.message || 'network error');
}

let onLoggedOut: (() => void) | undefined;
export function setLoggedOutHandler(fn: () => void) {
	onLoggedOut = fn;
}

// ---- banks and fetching -------------------------------------------------------

/** The bank (Pennywise 1 "txdb" name, e.g. "HDFC") of a Pennywise 2 connector. */
const txdbOf = (c: Any) => String(c.bank || c.label || '').toUpperCase();

const BANK_ORDER = 'ui.bank_order';

async function bankList(): Promise<Any> {
	await fresh();
	const v = await p2('/views/banks');
	sameUser(String((await p2('/auth/session'))?.username ?? ''));
	const connectors: Any[] = v.banks ?? [];
	const out: Any[] = [];
	const seen = new Set<string>();
	for (const c of connectors) {
		const txdb = txdbOf(c);
		seen.add(txdb);
		out.push({
			id: c.id,
			txdb,
			label: c.label || txdb,
			configured: true,
			installed: !!c.has_login,
			login: !!c.has_login,
			p2: true,
			status: statusOf(c.id),
			lastRun: c.last_run ?? null,
			notes: c.last_run?.notes ?? [],
			/** Account id -> the first day saved, and whether that is the account's first payment. */
			since: Object.fromEntries((c.accounts ?? []).filter((a: Any) => a.first_on).map((a: Any) => [a.account_id, { on: a.first_on, start: a.from_start }]))
		});
	}
	// Banks that only have accounts (added by hand or by a statement): shown, never fetched.
	for (const a of views?.accounts.accounts ?? []) {
		if (a.archived) continue;
		const txdb = String(a.institution || a.name || 'Other').toUpperCase();
		if (seen.has(txdb)) continue;
		seen.add(txdb);
		out.push({ id: `inst:${txdb}`, txdb, label: a.institution || a.name, configured: true, installed: false, manual: true, p2: false, status: null });
	}
	const order: string[] = views?.settings?.settings?.[BANK_ORDER] ?? [];
	const rank = (id: string) => {
		const i = order.indexOf(id);
		return i === -1 ? 999 : i;
	};
	out.sort((a, b) => rank(a.id) - rank(b.id));
	takeJobs(v.jobs ?? []);
	startWatcher();
	return { banks: out };
}

const finished = (s: string) => s === 'done' || s === 'failed' || s === 'cancelled';

/** Pennywise 1's fetch status ({ stage, message, updated, qr? }) for each running bank. */
const status: Record<string, Any> = {};
const statusOf = (id: string) => status[id] ?? null;

function toStatus(job: Any): Any {
	// The live view of the bank's page: a new number means a new picture.
	return { ...stageOf(job), screen: job.screen_seq ?? 0 };
}

function stageOf(job: Any): Any {
	const msg = job.error || (job.progress ?? []).at(-1) || '';
	const updated = new Date().toISOString();
	switch (job.status) {
		case 'need_otp':
		case 'need_input':
			return { stage: 'otp-needed', message: msg || 'Waiting for the code', ask: askOf(job), updated };
		case 'qr':
			return { stage: 'qr-ready', message: msg, updated: String(job.need?.expires_at ?? updated), expires: job.need?.expires_at ?? '', qr: job.need?.png_b64 ? `data:image/png;base64,${job.need.png_b64}` : '' };
		case 'waiting':
		case 'saving':
			return { stage: job.status, message: msg, updated };
		case 'done':
			return { stage: 'done', message: msg, updated };
		case 'failed':
			return { stage: 'error', message: job.error || 'the fetch failed', updated };
		case 'cancelled':
			return { stage: 'cancelled', message: 'Cancelled', updated };
		default:
			return { stage: 'running', message: msg, updated };
	}
}

/** One bank's fetch, as the pages show it. */
export interface Fetching {
	/** The bank (connector) and the server's job. */
	bank: string;
	job: string;
	/** waiting, running, otp-needed, qr-ready, saving, done, error, cancelled. */
	stage: string;
	message: string;
	loggedIn: boolean;
	/** The number of the live picture (0: none). */
	screen: number;
	[more: string]: Any;
}
let polling: ReturnType<typeof setTimeout> | undefined;
/** The jobs this page saw running: only their end is news here. */
const live = new Set<string>();
/** The jobs of the round on the screen. A fetch that ended before the page opened is not one. */
const shown = new Set<string>();
let lastRows = '';
/** Fetches that are gone from the server and that no page was told about yet. */
let missed = 0;

/** What the server says about every bank's fetch now. */
function takeJobs(jobs: Any[]) {
	const open = jobs.some((j) => !finished(j.status));
	if (open && !live.size) shown.clear();
	const ended: Any[] = [];
	for (const j of jobs) {
		if (!finished(j.status)) live.add(j.id), shown.add(j.id);
		// It ended between two looks, in a round that this page follows.
		else if (open && !shown.has(j.id)) live.add(j.id), shown.add(j.id);
		if (finished(j.status) && live.delete(j.id)) ended.push(j);
		status[j.connector_id] = toStatus(j);
	}
	// Gone from the server (it was started again): the fetch stopped.
	const known = new Set(jobs.map((j) => j.id));
	const lost = [...live].filter((id) => !known.has(id));
	for (const id of lost) live.delete(id);
	const rows: Fetching[] = jobs.filter((j) => shown.has(j.id)).map((j) => ({ ...toStatus(j), bank: j.connector_id, job: j.id, loggedIn: !!j.logged_in, result: j.result ?? null, warnings: j.warnings ?? [] }));
	const key = JSON.stringify(rows.map(({ updated: _, ...r }) => r));
	missed += lost.length;
	// Between two change streams nobody listens: then it is said again at the next look.
	if ((key !== lastRows || missed) && sources.size) {
		emit('fetches', { rows, lost: missed });
		lastRows = key;
		missed = 0;
	}
	if (ended.length || lost.length) {
		invalidate();
		for (const j of ended) emit('fetch-done', { bank: j.connector_id });
		emit('snapshot', {});
	}
	clearTimeout(polling);
	if (live.size) polling = setTimeout(look, 1200);
}
async function look() {
	try {
		takeJobs((await p2('/jobs/current')).jobs ?? []);
	} catch {
		if (live.size) polling = setTimeout(look, 3000);
	}
}

// Every open page looks for a running fetch, so the QR and Watch show on all
// of them, not only on the page that pressed Fetch.
let watcher: ReturnType<typeof setInterval> | undefined;
function lookForJob() {
	if (live.size || (typeof document !== 'undefined' && document.hidden)) return;
	void look();
}
function startWatcher() {
	if (watcher || typeof window === 'undefined') return;
	watcher = setInterval(lookForJob, 4000);
	document.addEventListener('visibilitychange', lookForJob);
	lookForJob();
}

// ---- the local model's run --------------------------------------------------

let aiTimer: ReturnType<typeof setTimeout> | undefined;
/** A reload reads everything and a save waits for it: during a run it comes at most this often. */
const AI_RELOAD = 30_000;
let aiReloaded = 0;
/** The answers that the page shows already. */
let aiShown = -1;
/** Tells the page how the run goes, and follows it while it works. The model's
 *  answers are not in the change stream, so the page reloads as they come. */
function aiSay(g: Any) {
	const run = g?.run;
	if (!run) return;
	emit('ai', run);
	clearTimeout(aiTimer);
	if (!run.running) aiShown = -1;
	else if (aiShown < 0) aiShown = run.done;
	if (run.running) aiTimer = setTimeout(aiLook, 3000);
}
async function aiLook() {
	try {
		const g = await p2('/views/guesses');
		if (!g.run.running || (g.run.done !== aiShown && Date.now() - aiReloaded > AI_RELOAD)) {
			[aiReloaded, aiShown] = [Date.now(), g.run.done];
			invalidate();
			emit('snapshot', {});
		}
		aiSay(g);
	} catch {
		aiTimer = setTimeout(aiLook, 10_000);
	}
}

// ---- events -----------------------------------------------------------------

type Listener = (ev: MessageEvent) => void;
const sources = new Set<BridgeEvents>();
function emit(name: string, data: Any) {
	for (const s of sources) s.fire(name, data);
}

/** What the bridge listens to for changes. The preview swaps in a fake (mock.ts). */
export let changesFactory: () => { onmessage: ((seq: number) => void) | null; onopen: (() => void) | null; onerror: (() => void) | null; close(): void } = () => {
	const es = new EventSource('/api/v1/changes');
	const h = { onmessage: null as ((seq: number) => void) | null, onopen: null as (() => void) | null, onerror: null as (() => void) | null, close: () => es.close() };
	es.onopen = () => h.onopen?.();
	es.onerror = () => h.onerror?.();
	es.addEventListener('seq', (e) => h.onmessage?.(Number((e as MessageEvent).data)));
	return h;
};
export function setChangesFactory(f: typeof changesFactory) {
	changesFactory = f;
}

/** Where the change log stood when this page last heard of it: it lives longer than one stream. */
let lastSeq = -1;

/** Looks like an EventSource to the store: Pennywise 1's event names, from Pennywise 2's change stream. */
export class BridgeEvents {
	static readonly CLOSED = 2;
	readyState = 0;
	onopen: (() => void) | null = null;
	onerror: (() => void) | null = null;
	private listeners = new Map<string, Listener[]>();
	private inner = changesFactory();
	private ping: ReturnType<typeof setInterval>;

	constructor() {
		sources.add(this);
		this.inner.onopen = () => {
			this.readyState = 1;
			this.onopen?.();
		};
		this.inner.onerror = () => {
			this.readyState = BridgeEvents.CLOSED;
			this.onerror?.();
		};
		this.inner.onmessage = (seq) => {
			// The first number of a page is where the log stands now, not a change, unless the data loaded
			// before it or loads now: a change in between was not heard. The same goes for another number after a reconnect.
			if (lastSeq === -1 ? snap || building : seq !== lastSeq) {
				invalidate();
				this.fire('snapshot', {});
			}
			lastSeq = seq;
		};
		// Pennywise 1's watchdog wants a sign of life every 15 s.
		this.ping = setInterval(() => this.readyState === 1 && this.fire('ping', {}), 15_000);
	}
	addEventListener(name: string, fn: Listener) {
		this.listeners.set(name, [...(this.listeners.get(name) ?? []), fn]);
	}
	fire(name: string, data: Any) {
		for (const fn of this.listeners.get(name) ?? []) fn(new MessageEvent(name, { data: JSON.stringify(data) }));
	}
	close() {
		this.readyState = BridgeEvents.CLOSED;
		clearInterval(this.ping);
		sources.delete(this);
		this.inner.close();
	}
}

// ---- the old /api calls -------------------------------------------------------------

/** A log out that did not reach the server: its session is still open there. */
const LOGOUT = 'pw.logout';
/** The log out counts here from now on, also when the server does not hear it. */
export function logOutHere() {
	save(LOGOUT, '1');
	loggedOut();
}
/** True when the server knows that the user is gone. */
async function endSession(wait = 6000): Promise<boolean> {
	try {
		await p2('/auth/logout', { body: {}, timeout: wait });
	} catch (e) {
		// "Log in first" says the same: there is no session.
		if (!(e instanceof P2Error && e.status === 401)) return false;
	}
	save(LOGOUT, null);
	return true;
}

async function session(): Promise<Any> {
	try {
		const s = await p2('/auth/session', { timeout: 6000 });
		// The page still shows another user's data: its writes must not get this user's token.
		if (otherThanShown(String(s.username ?? ''))) return { loggedIn: false };
		setCsrf(s.csrf);
		if (load(LOGOUT)) {
			if (!(await endSession())) throw new Error('The log out did not reach the server.');
			return { loggedIn: false };
		}
		return { loggedIn: !!s.unlocked, username: s.username, demo: false };
	} catch (e) {
		if (e instanceof P2Error && (e.status === 401 || e.status === 423)) {
			if (e.status === 401) save(LOGOUT, null); // the server has no session: nothing is left to end
			return { loggedIn: false };
		}
		throw e;
	}
}

/** A new password with the recovery code: it opens a new session. */
export async function recover(body: Any): Promise<{ recovery: string }> {
	forgetViews();
	const r = await p2('/auth/recover', { body });
	save(LOGOUT, null);
	setCsrf(r.csrf);
	invalidate();
	return r;
}

/** The user logged out, and the server did not hear it: nothing may open by itself. */
export const loggedOutHere = () => load(LOGOUT) === '1';
/** The password opened the saved data after that: only the server's old session is left to end. */
export function openedOffline() {
	if (load(LOGOUT)) save(LOGOUT, 'server');
}

/** The user of this browser's session when the server locked the vault, else ''. Null: the server did not answer. */
export async function lockedUser(wait = 6000): Promise<string | null> {
	if (loggedOutHere()) return ''; // only the password opens
	try {
		const s = await p2('/auth/session', { timeout: wait });
		if (s.unlocked || otherThanShown(String(s.username ?? ''))) return '';
		setCsrf(s.csrf);
		// The old session of a log out that the server did not hear, before the saved data was opened.
		if (load(LOGOUT)) {
			if (!(await endSession(wait))) return null;
			loggedOut();
			return '';
		}
		return String(s.username ?? '');
	} catch (e) {
		return e instanceof P2Error && e.status === 401 ? '' : null;
	}
}
/** The vault opened without the login form: old reads go. */
export function unlockedHere() {
	forgetViews();
	invalidate();
}

async function login(body: Any): Promise<Any> {
	const username = String(body?.username ?? '').trim();
	const password = String(body?.password ?? '');
	forgetViews();
	// Already signed in but the vault is locked: the password unlocks it.
	if (!username) {
		const r = await p2('/auth/unlock', { body: { password } });
		if (r?.csrf) setCsrf(r.csrf);
		invalidate();
		return { ok: true };
	}
	const r = await p2('/auth/login', { body: { username, password, ...(body?.totp ? { totp: body.totp } : {}) }, timeout: 15000 });
	forgetViews(); // the old page may have read its data once more in the meantime
	save(LOGOUT, null); // a new session; the old one is no longer this browser's
	setCsrf(r.csrf);
	invalidate();
	return { ok: true };
}

/** The demo account, when the server offers one (a sign-in with made-up data). */
export async function demoLogin(): Promise<boolean> {
	const d = await p2('/auth/demo');
	if (!d?.enabled) return false;
	await login({ username: d.username, password: d.password });
	return true;
}

export async function demoAvailable(): Promise<boolean> {
	try {
		return !!(await p2('/auth/demo'))?.enabled;
	} catch {
		return false;
	}
}

async function write(body: Any): Promise<Any> {
	await fresh();
	const done = await runWrite(body.args, { views: views!, snap });
	invalidate();
	emit('snapshot', {});
	return { ok: true, ...(typeof done === 'string' ? { cmd: done || undefined } : done) };
}

/** Pennywise 1's api.get/post/del, answered by Pennywise 2. */
export async function handle(method: string, path: string, body?: Any): Promise<Any> {
	try {
		return await route(method, path.split('?')[0], body);
	} catch (e) {
		throw asBridge(e);
	}
}

async function route(method: string, path: string, body: Any): Promise<Any> {
	const m = (re: RegExp) => path.match(re);
	let x: RegExpMatchArray | null;
	if (path === '/session') return session();
	if (path === '/login') return login(body);
	if (path === '/logout') {
		logOutHere();
		await endSession();
		views = snap = null;
		forgetViews();
		invalidate();
		return { ok: true };
	}
	if (path === '/about') {
		const s = await p2('/auth/session').catch(() => null);
		return { developer: false, modules: {}, reader: true, server: 'pennywise-2', safeOrigin: s?.safe_origin ?? null, version: s?.version ? `2 · v${s.version}` : '2' };
	}
	if (path === '/developer') return { developer: false, modules: {} };
	if (path === '/txdb') return write(body);
	if (path === '/banks' && method === 'GET') return bankList();
	if (path === '/bank-order') {
		await p2('/commands', { body: { cmd_id: newId(), name: 'setting.set', args: { key: BANK_ORDER, value: body?.ids ?? [] } } });
		invalidate();
		return { ok: true };
	}
	if (path === '/fetch/answer') {
		const r = await p2(`/jobs/${encodeURIComponent(body.job)}/answer`, { body: { value: String(body.value ?? ''), asks: body.asks } });
		void look();
		return r;
	}
	if (path === '/fetch/cancel') {
		takeJobs((await p2(`/jobs/${encodeURIComponent(body?.job || 'all')}/cancel`, { body: {} })).jobs ?? []);
		return { ok: true };
	}
	if (path === '/fetch') {
		const ids: string[] = (body?.ids ?? []).filter((id: string) => !id.startsWith('inst:'));
		if (!ids.length) throw new BridgeError(400, 'This bank has no login in Pennywise 2 yet, so it cannot fetch.');
		const r = await p2('/banks/fetch-many', { body: { ids, full: !!body.full } });
		takeJobs(r.jobs ?? []);
		return { not_started: r.not_started ?? [] };
	}
	if ((x = m(/^\/banks\/([^/]+)$/)) && method === 'DELETE') {
		const id = decodeURIComponent(x[1]);
		if (id.startsWith('inst:')) throw new BridgeError(400, 'This bank has no login to remove.');
		return p2(`/banks/${encodeURIComponent(id)}/remove`, { body: {} });
	}
	if (m(/^\/banks\/[^/]+(\/env|\/install)?$/)) throw new NotYet('Bank setup from this screen');
	if (path === '/receipts/pending') return { files: [] };
	if (path === '/receipts/reader') return { reader: true, ready: true, inbox: '', model: 'Pennywise 2' };
	if (path === '/receipts/scan' || path === '/receipts/pending/remove') return { ok: true };
	if (path === '/calendar') return method === 'GET' ? p2('/calendar') : p2('/calendar', { body: body ?? {} });
	if ((x = m(/^\/ai\/(ask|dismiss|restore)$/))) {
		const r = await p2(`/guess/${x[1] === 'ask' ? 'run' : x[1]}`, { body: { ids: body?.ids ?? [] } });
		invalidate();
		emit('snapshot', {});
		return r;
	}
	if (path === '/cashew/sync') throw new NotYet('Cashew sync');
	throw new BridgeError(404, `not found: ${path}`);
}

/** The photo types the server keeps as they are (crates/server/src/bills.rs `sniff`). */
const KEPT = ['image/jpeg', 'image/png', 'image/webp'];
/** The server's limit (bills.rs MAX_PHOTO), with room to spare. */
const MAX_BYTES = 11 * 1024 * 1024;
/** The longest side a re-encoded photo keeps: still sharp for the reader. */
const MAX_SIDE = 3000;

/** Any image the browser can open becomes a photo the server takes: other
 *  types (GIF, BMP, AVIF, HEIC where the browser opens it) and photos over the
 *  size limit are drawn again as a JPEG. */
async function asUploadable(file: File): Promise<Blob> {
	if (KEPT.includes(file.type) && file.size <= MAX_BYTES) return file;
	let bmp: ImageBitmap;
	try {
		bmp = await createImageBitmap(file);
	} catch {
		throw new BridgeError(
			400,
			/hei[cf]/i.test(file.type + file.name)
				? 'This browser cannot open HEIC photos. Set the phone camera to JPEG ("Most compatible"), or share the photo as JPEG.'
				: `"${file.name}" is not an image this browser can open.`
		);
	}
	const scale = Math.min(1, MAX_SIDE / Math.max(bmp.width, bmp.height));
	const canvas = new OffscreenCanvas(Math.round(bmp.width * scale), Math.round(bmp.height * scale));
	canvas.getContext('2d')!.drawImage(bmp, 0, 0, canvas.width, canvas.height);
	bmp.close();
	for (const quality of [0.9, 0.8, 0.65]) {
		const out = await canvas.convertToBlob({ type: 'image/jpeg', quality });
		if (out.size <= MAX_BYTES) return await withCameraData(out, file);
	}
	throw new BridgeError(400, `"${file.name}" is too large, even made smaller.`);
}

/** When a picture was made: the date in its name (a screenshot), else the file's own. A file that is
 *  as new as this moment is a copy that the phone made just now, and says nothing. `weak`: the date
 *  of a file is the day of a download as often as the day of the photo; the printed one goes first. */
export function madeAt(file: { name: string; lastModified: number }, now = Date.now()): { taken: string; weak: boolean } {
	const two = (n: number) => String(n).padStart(2, '0');
	const say = (d: Date) => `${d.getFullYear()}-${two(d.getMonth() + 1)}-${two(d.getDate())} ${two(d.getHours())}:${two(d.getMinutes())}:${two(d.getSeconds())}`;
	const m = /(?<!\d)(20\d\d)[-_.]?([01]\d)[-_.]?([0-3]\d)(?:[-_ .T]*(?:at )?(?:([0-2]\d)[-_.:]?([0-5]\d)[-_.:]?([0-5]\d)\d{0,3}|(\d)[.:]([0-5]\d)[.:]([0-5]\d))(?:\s*([AP])M)?)?(?!\d)/i.exec(file.name);
	if (m) {
		const day = [+m[1], +m[2] - 1, +m[3]] as const;
		const d = new Date(...day);
		if (d.getMonth() === day[1] && d.getDate() === day[2] && d.getTime() <= now) {
			const hour = m[4] ?? m[7];
			const h = m[10] ? (+hour % 12) + (/p/i.test(m[10]) ? 12 : 0) : +(hour ?? 0);
			if (!hour || h > 23) return { taken: `${m[1]}-${m[2]}-${m[3]} 00:00:00`, weak: false };
			const clock = [h, +(m[5] ?? m[8]), +(m[6] ?? m[9])] as const;
			// A Pixel names its photos by the time in Greenwich.
			return { taken: say(/^PXL_/i.test(file.name) ? new Date(Date.UTC(...day, ...clock)) : new Date(...day, ...clock)), weak: false };
		}
	}
	if (!file.lastModified || now - file.lastModified < 120_000) return { taken: '', weak: false };
	return { taken: say(new Date(file.lastModified)), weak: true };
}

/** What a header can carry of it. A name can hold half a letter: that must not stop the upload. */
function about(v: { name: string; way?: string }): string {
	try {
		return encodeURIComponent(JSON.stringify({ ...v, name: [...v.name].slice(0, 200).join('') }));
	} catch {
		return '';
	}
}
/** Pennywise 1's receipt photo upload → a Pennywise 2 bill (read on the server).
 *  With `pageOf`, the photo is one more page of that bill. `came`: what "Photo info" says about its way here. */
export async function uploadBill(file: File, txnId?: string, pageOf?: string, password: (wrong: boolean) => Promise<string | null> = async () => null, came: { name?: string; way?: string; /** What this device read on it: names and amounts, for the reader. */ items?: { description: string; amount: number }[] } = {}): Promise<{ file: string; scanning: boolean; here: boolean; /** It is the bill of another payment. */ other?: boolean }> {
	if (isPdf(file)) {
		// Each page is a photo of the same bill. Sent again after a break, the server knows the pages it has.
		const [first, ...rest] = await pdfPages(file, password);
		const page = (n: number) => ({ name: file.name, way: `pdf ${n}/${rest.length + 1}` });
		const bill = await uploadBill(first, txnId, pageOf, undefined, page(1));
		for (const [n, p] of rest.entries()) await uploadBill(p, undefined, pageOf ?? bill.file, undefined, page(n + 2));
		return bill;
	}
	try {
		const raw = await asUploadable(file);
		const { taken, weak } = madeAt(file);
		const q = new URLSearchParams({ ...(txnId ? { txn: txnId } : {}), ...(pageOf ? { page_of: pageOf } : {}), ...(taken ? { taken } : {}), ...(weak ? { weak: '1' } : {}) }).toString();
		// For "Photo info". In a header: an address with a name in it could end in a log.
		const { items, ...rest } = came;
		const seen = items?.length ? encodeURIComponent(JSON.stringify(items.slice(0, 80).map((i) => ({ d: String(i.description).slice(0, 80), a: Number(i.amount) || 0 })))) : '';
		const r = await p2(`/bills${q ? '?' + q : ''}`, { raw, headers: { 'x-pw-photo': about({ name: file.name, ...rest }), ...(seen && seen.length <= 16_000 ? { 'x-pw-items': seen } : {}) } });
		invalidate();
		emit('snapshot', {});
		return { file: r.id, scanning: !r.here, here: !!r.here, other: !!r.other };
	} catch (e) {
		// fetch() itself failed: the server is not running or not reachable.
		if (e instanceof TypeError) throw new BridgeError(0, `Could not reach pennywise at ${location.host}. Check the address and that the server runs, then try again.`);
		throw asBridge(e);
	}
}

export async function turnBillPhoto(id: string, turn: number): Promise<void> {
	try {
		await p2(`/bills/${encodeURIComponent(id)}/turn`, { body: { turn } });
	} catch (e) {
		throw asBridge(e);
	}
	invalidate();
	emit('snapshot', {});
}

/** Hide the second copy of payments saved twice in two wordings. */
export async function mergeCopies(keep?: string, drop?: string): Promise<{ hidden: number; left: Any[]; cmd: string }> {
	const args = keep && drop ? { keep, drop } : {};
	const cmd = newId();
	const r = await p2('/commands', { body: { cmd_id: cmd, name: 'txn.merge_copies', args } });
	invalidate();
	emit('snapshot', {});
	return { ...(r?.result ?? r), cmd };
}

/** Look at every payment for moves between the user's own accounts. */
export async function findTransfers(): Promise<{ linked: number; suggested: number; copies: number }> {
	const r = await p2('/commands', { body: { cmd_id: newId(), name: 'transfer.scan', args: { all: true } } });
	invalidate();
	emit('snapshot', {});
	return r?.result ?? r;
}

/** Find the categories of a bill from its item names, with the local model. */
export async function findBillCategories(id: string): Promise<void> {
	try {
		await p2(`/bills/${encodeURIComponent(id)}/categories`, { body: {} });
	} catch (e) {
		if (e instanceof TypeError) throw new BridgeError(0, `Could not reach pennywise at ${location.host}.`);
		throw asBridge(e);
	}
}
/** How the reader is doing with a bill. `null`: it is done with it. */
export async function billLive(id: string): Promise<{ stage: string; text: string } | null> {
	try {
		return await p2(`/bills/${encodeURIComponent(id)}/live`);
	} catch (e) {
		if ((e as { status?: number }).status === 404) return null;
		throw e;
	}
}

/** Read a bill's photo again with the local model (replaces what was read). */
export async function rereadBill(id: string): Promise<void> {
	try {
		await p2(`/bills/${encodeURIComponent(id)}/read`, { body: {} });
		invalidate();
		emit('snapshot', {});
	} catch (e) {
		if (e instanceof TypeError) throw new BridgeError(0, `Could not reach pennywise at ${location.host}.`);
		throw asBridge(e);
	}
}

/** Cut a photo of each item out of the bill's photo (the server's cropper). Returns how many it found. */
export async function cropBill(id: string): Promise<{ found: number; lines: number }> {
	try {
		const r = await p2(`/bills/${encodeURIComponent(id)}/item-photos`, { body: {} });
		invalidate();
		emit('snapshot', {});
		return { found: r.found ?? 0, lines: r.lines ?? 0 };
	} catch (e) {
		if (e instanceof TypeError) throw new BridgeError(0, `Could not reach pennywise at ${location.host}.`);
		throw asBridge(e);
	}
}

/** Where a bill's photo is (Pennywise 1 used /api/receipts/{id}/image). */
const photoPath = (id: string) => `/api/v1/bills/${encodeURIComponent(id)}/photo`;
/** The server turns a photo upright. A new turn is a new address, or the browser shows the old picture. */
const turned = (turn?: number) => (turn ? `?v=${turn}` : '');
export const photoInfoUrl = (id: string) => photoPath(id) + '/info';
export let billPhoto = (id: string, turn?: number) => photoPath(id) + turned(turn);
/** A small copy of it, for lists. */
export let smallPhoto = (id: string, turn?: number) => photoPath(id) + '/small' + turned(turn);
export function setBillPhoto(f: (id: string) => string) {
	billPhoto = smallPhoto = f;
}
